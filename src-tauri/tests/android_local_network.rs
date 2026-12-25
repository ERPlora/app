//! Guard for the Android permissions the till needs to reach its hardware.
//!
//! Android's twin of `macos_local_network.rs`, and the same failure mode: a missing permission
//! does not raise anything. It makes the hardware **quietly unreachable** — the sweep of port 9100
//! becomes 254 timeouts and the till reports an empty venue while the printer sits there switched
//! on. The installable app is the ONLY way to the hardware, so this is the whole hardware story on
//! Android, not a corner of it.
//!
//! What makes Android worse than macOS is *where the declaration lives*. `gen/android` is a
//! **generated** project, and this is what `cargo tauri android init` actually does with it —
//! measured with tauri-cli 2.11.2 on this tree, not read in a changelog:
//!
//! - with the manifest present, it leaves the file **untouched**: the hand-written permissions and
//!   comments survive, and `git status` comes back clean;
//! - with the manifest **missing**, it writes Tauri's template back — `INTERNET` and nothing else.
//!   Gone: the four hardware permissions and the `erplora://` intent filter. Kept: the
//!   leanback feature and the file provider, which come from the template.
//!
//! So the hazard is not "someone reruns init", it is "the file is not there when init runs": a
//! `rm -rf gen/android` to unstick Gradle, a merge that drops the file, a clean checkout on a
//! machine where it was wiped. And the loss is completely silent — the APK still builds, still
//! installs, still runs. Only the printers stop existing.
//!
//! So the declaration is kept in two places on purpose (the same reason Android alone needs the
//! deep-link scheme declared twice):
//!
//! 1. in the plugin's own Android library manifest, under `crates/`, where no generator reaches —
//!    the manifest merger folds it back into the APK even if `gen/android` is thrown away and
//!    rebuilt from scratch;
//! 2. in the generated app manifest, which is what a reader opens first.
//!
//! These tests are the tripwire on both, plus one on the release job, which is the only place the
//! *merged* manifest exists at all.
//!
//! Why loudly, and not "it will be obvious": asking for a permission the merged manifest never
//! declared is not answered with a dialog. Android answers DENIED immediately, forever, without
//! showing the user anything, and the till would send the user looking in the device settings for
//! a toggle that does not exist.
//!
//! The local network permission is the one that goes the other way: below targetSdk 37 declaring
//! it is the bug, because it takes away the grant Android 17 makes on its own.

mod xml;

use std::fs;
use std::path::PathBuf;

use xml::without_comments;

/// Everything the merged manifest must declare for the till to reach a network printer and tell
/// the kitchen about it.
///
/// `INTERNET` is in the list even though Tauri's template writes it: it is also what gives the app
/// the local network while it targets an API below 37, on every Android. `ACCESS_LOCAL_NETWORK` is
/// not in the list: whether it may be declared depends on the targetSdk ([`SDK_LOCAL_NETWORK`]).
const REQUIRED: &[&str] = &[
    "android.permission.INTERNET",
    "android.permission.ACCESS_NETWORK_STATE",
    "android.permission.CHANGE_WIFI_MULTICAST_STATE",
    "android.permission.POST_NOTIFICATIONS",
    // Bluetooth Classic SPP printing. Runtime permission since API 31, and
    // the same silent failure as the LAN one: without it the bonded list is empty and the till
    // reports no bluetooth printers.
    "android.permission.BLUETOOTH_CONNECT",
    // Reading the staff badge off the device's own reader. An install-time `normal`
    // permission — no dialog, so it is not in `PermissionPolicy` — but the same "declared or
    // nothing" rule applies: without it `enableReaderMode` throws and a tablet cannot enrol a card.
    "android.permission.NFC",
    // A module asking where the device is; the first one is `attendance`, which can
    // require the employee to clock in near the venue. RUNTIME permissions: wry's
    // `RustWebChromeClient.onGeolocationPermissionsShowPrompt` asks for them when a page calls
    // `navigator.geolocation`. Without the declaration the request is answered DENIED with no
    // dialog, the page gets PERMISSION_DENIED, and a personal-device clock-in is rejected forever.
    "android.permission.ACCESS_FINE_LOCATION",
    "android.permission.ACCESS_COARSE_LOCATION",
    // Giving a WiFi printer the shop's WiFi from the tablet: joining the open network the printer
    // broadcasts (`ConnectivityManager.requestNetwork`), and reading the name of the WiFi the
    // tablet is on to fill in the shop's. Install-time `normal` permissions: no dialog, but without
    // the declaration the request throws and the name is never read.
    "android.permission.CHANGE_NETWORK_STATE",
    "android.permission.ACCESS_WIFI_STATE",
];

/// What no manifest may declare: Google Play refuses every build with a foreground-service
/// permission until Play Console has its declaration, with a video of the service running. The app
/// keeps the screen on while it is open instead (`android_keep_screen_on.rs`). A prefix, so the
/// typed variants (`_SPECIAL_USE`, `_DATA_SYNC`…) count too.
const FOREGROUND_SERVICE: &str = "android.permission.FOREGROUND_SERVICE";

/// The hardware feature the NFC permission drags in behind it.
///
/// This is not a permission and it is not decoration. Declaring `android.permission.NFC` makes
/// Google Play add an **implicit** `android.hardware.nfc` requirement, and Play then hides the app
/// from every device without an NFC chip. That is most cheap counter tablets — the customers
/// LEAST likely to own a USB reader and most in need of the app. The listing would narrow because
/// of a convenience feature, and nothing in the build would say so.
const NFC_FEATURE: &str = "android.hardware.nfc";

/// The hardware feature the location permissions drag in behind them.
///
/// Same trap as [`NFC_FEATURE`], and NOT gated by the target SDK: only the `.gps` / `.network`
/// sub-features stop being implied at targetSdk 21, the parent `android.hardware.location` is
/// implied by ACCESS_COARSE_LOCATION / ACCESS_FINE_LOCATION whatever the target (read back with
/// aapt2 off an APK at minSdk 24 / targetSdk 36). The till does not need a location at all; only
/// a module like `attendance` asks for one, on a personal phone, and degrades when there is none.
const LOCATION_FEATURE: &str = "android.hardware.location";

/// Every hardware feature that one of the permissions in [`REQUIRED`] implies and the till can
/// live without. Each one must be declared `required="false"` or Play hides the app from every
/// device lacking it.
const OPTIONAL_FEATURES: &[&str] = &[NFC_FEATURE, LOCATION_FEATURE, WIFI_FEATURE];

/// The hardware feature `CHANGE_WIFI_MULTICAST_STATE` drags in behind it: same trap as
/// [`NFC_FEATURE`] (aapt2: `uses-implied-feature: name='android.hardware.wifi' reason='requested
/// android.permission.CHANGE_WIFI_MULTICAST_STATE permission'`). The permission only serves the
/// mDNS half of printer discovery; a till on Ethernet or mobile data works the same.
const WIFI_FEATURE: &str = "android.hardware.wifi";

/// What no manifest may declare: the microphone. ERPlora only takes text (to talk, the person uses
/// the keyboard's microphone), so the app never records. Declared anyway, Android lists the
/// microphone among the app's permissions and the Google Play listing has to say the app collects
/// audio. The feature only kept `RECORD_AUDIO` from hiding the app from devices without a
/// microphone, so it goes with it.
const MICROPHONE: &[&str] = &[
    "android.permission.RECORD_AUDIO",
    "android.permission.MODIFY_AUDIO_SETTINGS",
    "android.hardware.microphone",
];

/// Android 17's local network permission. Unlike everything in [`REQUIRED`], whether a manifest may
/// declare it depends on the app's targetSdk: see [`SDK_LOCAL_NETWORK`].
const LOCAL_NETWORK: &str = "android.permission.ACCESS_LOCAL_NETWORK";

/// The targetSdk from which Android blocks the local network unless the app declares and asks for
/// [`LOCAL_NETWORK`]. Below it, Android 17 grants the permission on its own to every app with
/// `INTERNET` — but only to an app that does NOT declare it: declared, it becomes one more runtime
/// permission that nobody granted, and every printer on the LAN times out. Measured on a tablet
/// with Android 17: apps at targetSdk 36 that declare only `INTERNET` hold it granted, the ones that
/// also declare it (this till among them) hold it denied.
const SDK_LOCAL_NETWORK: u32 = 37;

/// The manifest of the generated Android project — the one a lost file makes `android init` rewrite.
const APP_MANIFEST: &str = include_str!("../gen/android/app/src/main/AndroidManifest.xml");

/// The build script of the generated Android project, where the app's targetSdk is set.
const APP_BUILD_SCRIPT: &str = include_str!("../gen/android/app/build.gradle.kts");

/// The release job, the only place where the *merged* manifest of a real APK can be read back.
const RELEASE_WORKFLOW: &str = include_str!("../../.github/workflows/tauri-release.yml");

/// Permissions actually DECLARED by a manifest, read out of its live `<uses-permission>` tags.
///
/// Deliberately not a `contains()` on the raw text: these manifests carry long comments that name
/// `ACCESS_LOCAL_NETWORK` and explain why it is there, so a text search would keep passing on the
/// prose after the tag itself was gone. A guard that goes green on the wreckage is worse than no
/// guard at all.
fn declared_permissions(manifest: &str) -> Vec<String> {
    declared_names(manifest, "<uses-permission")
}

/// The `android:name` of every live `tag` element of a manifest (`<uses-permission`, `<uses-feature`).
fn declared_names(manifest: &str, tag: &str) -> Vec<String> {
    without_comments(manifest)
        .split(tag)
        .skip(1)
        .filter_map(|tag| {
            tag.split("android:name=\"")
                .nth(1)
                .and_then(|value| value.split('"').next())
                .map(str::to_owned)
        })
        .collect()
}

/// The plugin's Android library manifest: the copy of the declaration that lives outside `gen/`.
fn plugin_manifest_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../crates/tauri-plugin-erplora-android/android/src/main/AndroidManifest.xml")
}

// ── The guard reads tags, not prose ─────────────────────────────────────────────────────────────

#[test]
fn a_commented_out_permission_does_not_count_as_declared() {
    // How a permission usually disappears: someone comments it out "for a minute" while chasing
    // something else. The prose around it still names it — this manifest explains every permission
    // it declares — so a text search would call it declared and wave the regression through. This
    // is the test that keeps the rest of the file from going quietly vacuous.
    let manifest = r#"<manifest>
        <uses-permission android:name="android.permission.INTERNET" />
        <!-- ACCESS_LOCAL_NETWORK is what lets the sweep reach port 9100:
             <uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" /> -->
    </manifest>"#;

    assert_eq!(declared_permissions(manifest), ["android.permission.INTERNET"]);
}

#[test]
fn an_unterminated_comment_hides_everything_after_it() {
    // A stray `<!--` swallows the rest of the file for Android too, so the guard must read it the
    // way the platform does. Reporting the swallowed tags as declared would be the guard telling
    // us a broken manifest is fine.
    let manifest = r#"<manifest>
        <!-- oops
        <uses-permission android:name="android.permission.ACCESS_LOCAL_NETWORK" />
    </manifest>"#;

    assert!(declared_permissions(manifest).is_empty());
}

// ── The generated manifest still declares what the shell asks for ───────────────────────────────

#[test]
fn the_generated_manifest_declares_every_permission_the_till_needs() {
    let declared = declared_permissions(APP_MANIFEST);
    for permission in REQUIRED {
        assert!(
            declared.iter().any(|d| d == permission),
            "{permission} is no longer declared in gen/android/app/src/main/AndroidManifest.xml.\n\
             That file belongs to a GENERATED project: if it goes missing, `cargo tauri android \
             init` writes Tauri's template back, and the template declares INTERNET and nothing \
             else. Put it back — the full list lives in \
             crates/tauri-plugin-erplora-android/android/src/main/AndroidManifest.xml.\n\
             Declared right now: {declared:?}"
        );
    }
}

#[test]
fn the_generated_manifest_is_not_the_bare_template_again() {
    // The shape of the regression, not just its parts. A project regenerated over a missing file
    // declares exactly one permission — verified by doing it: the failure below is the message
    // this test printed against the template `cargo tauri android init` really wrote. Landing back
    // there is the accident this whole file exists for, and it deserves one sentence that says so
    // rather than five separate "missing X" failures.
    let declared = declared_permissions(APP_MANIFEST);
    assert!(
        declared.len() > 1,
        "the app manifest is back to Tauri's template ({declared:?}) — a regeneration was committed \
         and it took the hardware permissions and the erplora:// intent filter with it"
    );
}

// ── …and a regeneration cannot take the permissions away with it ────────────────────────────────

#[test]
fn the_permissions_also_live_where_regenerating_the_project_cannot_reach_them() {
    // The Android manifest merger folds a library module's `<uses-permission>` tags into the app
    // manifest at build time. Keeping the declaration in the plugin — which is a hand-written
    // crate, not a generated project — is what makes it survive `android init` by construction,
    // instead of surviving because nobody happened to run the command.
    let path = plugin_manifest_path();
    let manifest = fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "{}: {e}\n\
             The plugin ships no Android manifest, so the hardware permissions exist ONLY inside \
             the generated gen/android project. Lose that file once and `cargo tauri android init` \
             brings back a template without them — a green build and a till that never finds a \
             printer.",
            path.display()
        )
    });

    let declared = declared_permissions(&manifest);
    for permission in REQUIRED {
        assert!(
            declared.iter().any(|d| d == permission),
            "{permission} is missing from the plugin manifest, so a regenerated gen/android would \
             ship without it.\nDeclared right now: {declared:?}"
        );
    }
}

// ── The local network permission follows the targetSdk ──────────────────────────────────────────

/// The `targetSdk = N` a Gradle build script sets, read from a live line (a commented one does
/// not count).
fn target_sdk_of(script: &str) -> Option<u32> {
    script
        .lines()
        .find_map(|line| line.trim().strip_prefix("targetSdk = "))
        .and_then(|value| value.trim().parse().ok())
}

#[test]
fn the_target_sdk_is_read_off_a_live_line_of_the_build_script() {
    let script = "    defaultConfig {\n        // targetSdk = 99\n        targetSdk = 37\n    }\n";
    assert_eq!(target_sdk_of(script), Some(37));
    assert_eq!(target_sdk_of("// targetSdk = 99\n"), None);
    assert!(target_sdk_of(APP_BUILD_SCRIPT).is_some(), "gen/android/app/build.gradle.kts sets no targetSdk");
}

#[test]
fn the_local_network_permission_is_declared_only_once_the_app_targets_android_17() {
    let target = target_sdk_of(APP_BUILD_SCRIPT).expect("gen/android/app/build.gradle.kts sets no targetSdk");
    let plugin = fs::read_to_string(plugin_manifest_path()).expect("the plugin manifest");
    for (label, manifest) in [("gen/android", APP_MANIFEST), ("plugin", plugin.as_str())] {
        let declared = declared_permissions(manifest).iter().any(|p| p == LOCAL_NETWORK);
        if target < SDK_LOCAL_NETWORK {
            assert!(
                !declared,
                "the {label} manifest declares {LOCAL_NETWORK} while the app targets API {target}. \
                 Android 17 grants the local network on its own to an app below API \
                 {SDK_LOCAL_NETWORK} only if it does NOT declare it: declared, nobody grants it and \
                 every network printer times out («the printer does not answer»)"
            );
        } else {
            assert!(
                declared,
                "the app targets API {target} and the {label} manifest does not declare \
                 {LOCAL_NETWORK}: from API {SDK_LOCAL_NETWORK} on, Android blocks the local network \
                 unless the app declares the permission and asks for it"
            );
        }
    }
}

/// How the release step tells an APK with the wrong local network declaration for its targetSdk:
/// the two refusals, word for word.
const REFUSE_LOCAL_NETWORK_BELOW_17: &str =
    r#"if [ "$TARGET_SDK" -lt 37 ] && [ "$LOCAL_NETWORK" = yes ]; then"#;
const REFUSE_NO_LOCAL_NETWORK_FROM_17: &str =
    r#"if [ "$TARGET_SDK" -ge 37 ] && [ "$LOCAL_NETWORK" = no ]; then"#;

#[test]
fn the_release_build_checks_the_local_network_permission_against_the_target_sdk() {
    // The merged manifest is the one that counts, and a library the app links could fold the
    // permission back in: only the APK can say what really ships.
    let checked = permissions_checked_on_the_apk();
    assert!(
        !checked.iter().any(|p| p == LOCAL_NETWORK),
        "the release job requires {LOCAL_NETWORK} on every APK, also below API {SDK_LOCAL_NETWORK}, \
         where declaring it is what blocks the printers"
    );
    let step = hardware_check_step();
    assert!(
        step.contains(r#"TARGET_SDK=$(sed -n "s/^targetSdkVersion:'\([0-9]*\)'.*/\1/p" <<<"$BADGING")"#),
        "the release job never reads the targetSdk off the built APK"
    );
    for refusal in [REFUSE_LOCAL_NETWORK_BELOW_17, REFUSE_NO_LOCAL_NETWORK_FROM_17] {
        let body = step
            .split(refusal)
            .nth(1)
            .and_then(|rest| rest.split("\n          fi\n").next())
            .unwrap_or_else(|| panic!("the release job never checks: {refusal}"));
        assert!(body.contains("exit 1"), "the release job sees `{refusal}` and publishes anyway");
    }
}

// ── A permission must not narrow who can install the app ────────────────────────────────────────

/// Does this manifest say `feature` is OPTIONAL?
///
/// Read as a live `<uses-feature>` tag with `required="false"` on it, for the same reason
/// [`declared_permissions`] reads tags: the prose around it names the feature, and a `contains()`
/// would keep passing on the explanation after the tag was gone.
fn feature_is_optional(manifest: &str, feature: &str) -> bool {
    without_comments(manifest)
        .split("<uses-feature")
        .skip(1)
        .filter(|tag| {
            tag.split("android:name=\"")
                .nth(1)
                .and_then(|value| value.split('"').next())
                == Some(feature)
        })
        .any(|tag| {
            tag.split("android:required=\"")
                .nth(1)
                .and_then(|value| value.split('"').next())
                == Some("false")
        })
}

#[test]
fn a_manifest_that_only_talks_about_the_feature_does_not_declare_it_optional() {
    // The guard has to detect the positive before it is allowed to certify a negative. A manifest
    // that merely mentions the feature — in a comment, or requiring it — is NOT the opt-out.
    assert!(!feature_is_optional(
        r#"<manifest><!-- android.hardware.nfc required=false --></manifest>"#,
        NFC_FEATURE
    ));
    assert!(!feature_is_optional(
        r#"<manifest><uses-feature android:name="android.hardware.nfc" android:required="true" /></manifest>"#,
        NFC_FEATURE
    ));
    assert!(feature_is_optional(
        r#"<manifest><uses-feature android:name="android.hardware.nfc" android:required="false" /></manifest>"#,
        NFC_FEATURE
    ));
    // A sibling feature being optional says nothing about this one: `.gps` is not the parent.
    assert!(!feature_is_optional(
        r#"<manifest><uses-feature android:name="android.hardware.location.gps" android:required="false" /></manifest>"#,
        LOCATION_FEATURE
    ));
}

#[test]
fn an_implied_feature_does_not_hide_the_app_from_devices_without_it() {
    // Both copies, because either one alone would let the requirement back in: the merger takes
    // the STRICTEST of the two, so an app manifest that stays quiet while the plugin says
    // `required="false"` is fine, but a `required="true"` anywhere wins.
    for (name, manifest) in [
        ("gen/android/app/src/main/AndroidManifest.xml", APP_MANIFEST.to_string()),
        (
            "crates/tauri-plugin-erplora-android/.../AndroidManifest.xml",
            fs::read_to_string(plugin_manifest_path()).expect("the plugin manifest"),
        ),
    ] {
        for feature in OPTIONAL_FEATURES {
            assert!(
                feature_is_optional(&manifest, feature),
                "{name} declares a permission that implies {feature} without saying it is \
                 optional. Google Play adds that IMPLICIT requirement and hides the app from every \
                 device without it — the cheap counter tablets this till is for. Put back: \
                 <uses-feature android:name=\"{feature}\" android:required=\"false\" />"
            );
        }
    }
}

// ── The only check that reads the MERGED manifest ───────────────────────────────────────────────

#[test]
fn the_release_build_reads_the_permissions_back_off_the_apk() {
    // Everything above reads source files. None of it proves the merger actually folded the
    // plugin's declaration into the APK — the merged manifest exists only after
    // `cargo tauri android build`, in the one artifact a customer installs. The release job
    // already reads the app id back off that APK with `aapt dump badging`; the
    // permissions get the same treatment, because "the docs say the merger does it" is not a test.
    //
    // For this to bite, the job that runs it has to watch the file it reads: `test-shell.yml`
    // lists `tauri-release.yml` in its `paths` filter for exactly that reason.
    assert!(
        RELEASE_WORKFLOW.contains("dump permissions"),
        "the release job never asks the built APK which permissions it declares, so a merger that \
         quietly dropped them would ship"
    );
    // Read as the words of the step's own loop, not anywhere in the file: a comment that names a
    // permission, or `FOREGROUND_SERVICE` inside `FOREGROUND_SERVICE_SPECIAL_USE`, checks nothing.
    let checked = permissions_checked_on_the_apk();
    for permission in REQUIRED {
        assert!(
            checked.iter().any(|p| p == permission),
            "the release job does not check {permission} on the built APK"
        );
    }
    // And the features those permissions drag in with them (NFC, location). Invisible everywhere
    // else: an implicit hardware requirement breaks no build and fails no test — it just makes
    // Play stop offering the app to devices without that hardware, months later, silently.
    // Matched as the job's own regex (`: ?name=`) because aapt1 prints
    // `uses-feature-not-required:name=` and aapt2 puts a space after the colon, so the step
    // tolerates both. What must not disappear is the CHECK, one per feature.
    assert!(
        RELEASE_WORKFLOW.contains("uses-feature-not-required"),
        "the release job never reads back which features the built APK declares OPTIONAL"
    );
    for feature in OPTIONAL_FEATURES {
        assert!(
            RELEASE_WORKFLOW.contains(&format!("uses-feature-not-required: ?name='{feature}'")),
            "the release job never reads back whether the built APK still says {feature} is \
             OPTIONAL, so a merged manifest that requires it would ship and narrow the listing"
        );
    }
}

/// The location pair, on its own: the one `attendance` needs to geofence a clock-in from a
/// personal phone. Without it the WebView answers `PERMISSION_DENIED` with no dialog.
#[test]
fn the_location_permissions_are_declared_in_both_manifests() {
    let plugin = fs::read_to_string(plugin_manifest_path()).expect("the plugin manifest");
    for (label, manifest) in [("gen/android", APP_MANIFEST), ("plugin", plugin.as_str())] {
        let declared = declared_permissions(manifest);
        for permission in [
            "android.permission.ACCESS_FINE_LOCATION",
            "android.permission.ACCESS_COARSE_LOCATION",
        ] {
            assert!(
                declared.iter().any(|p| p == permission),
                "{label} manifest does not declare {permission}"
            );
        }
    }
}

// ── No microphone ───────────────────────────────────────────────────────────────────────────────

/// What a manifest declares of the [`MICROPHONE`], read as live tags.
fn microphone_declarations(manifest: &str) -> Vec<String> {
    declared_names(manifest, "<uses-permission")
        .into_iter()
        .chain(declared_names(manifest, "<uses-feature"))
        .filter(|name| MICROPHONE.contains(&name.as_str()))
        .collect()
}

#[test]
fn the_microphone_check_catches_what_the_manifests_declared() {
    let declared = r#"<manifest>
        <uses-permission android:name="android.permission.RECORD_AUDIO" />
        <uses-permission android:name="android.permission.MODIFY_AUDIO_SETTINGS" />
        <uses-feature android:name="android.hardware.microphone" android:required="false" />
    </manifest>"#;
    assert_eq!(microphone_declarations(declared), MICROPHONE);
    let commented = format!("<manifest><!-- {declared} --></manifest>");
    assert!(microphone_declarations(&commented).is_empty());
}

#[test]
fn no_manifest_asks_for_the_microphone() {
    let plugin = fs::read_to_string(plugin_manifest_path()).expect("the plugin manifest");
    for (label, manifest) in [("gen/android", APP_MANIFEST), ("plugin", plugin.as_str())] {
        let found = microphone_declarations(manifest);
        assert!(
            found.is_empty(),
            "the {label} manifest declares the microphone: {found:?}. The app never records, so \
             Android would list a permission it never uses and the Google Play listing would have \
             to say the app collects audio"
        );
    }
}

#[test]
fn the_release_build_does_not_require_the_microphone() {
    // The APK no longer declares it, so a step still demanding it would stop every release.
    let checked = permissions_checked_on_the_apk();
    let demanded: Vec<&String> = checked.iter().filter(|p| MICROPHONE.contains(&p.as_str())).collect();
    assert!(demanded.is_empty(), "the release job still requires {demanded:?} on the built APK");
    assert!(
        !hardware_check_step()
            .contains("uses-feature-not-required: ?name='android.hardware.microphone'"),
        "the release job still requires the built APK to say the microphone is optional, and an \
         APK without the microphone says nothing about it"
    );
}

// ── The release step reads the permissions of the APK ───────────────────────────────────────────

/// The release job's «Check hardware permissions on the APK» step, up to the next step.
fn hardware_check_step() -> &'static str {
    RELEASE_WORKFLOW
        .split("- name: Check hardware permissions on the APK")
        .nth(1)
        .and_then(|rest| rest.split("\n      - name:").next())
        .expect("the release workflow has no «Check hardware permissions on the APK» step")
}

/// The permissions the release job's «Check hardware permissions on the APK» step loops over
/// (`for P in … ; do`), word by word.
fn permissions_checked_on_the_apk() -> Vec<String> {
    let list = hardware_check_step()
        .split("for P in")
        .nth(1)
        .and_then(|rest| rest.split("; do").next())
        .expect("the permission check of the release job no longer loops over a list");
    list.split_whitespace().filter(|word| *word != "\\").map(str::to_string).collect()
}

#[test]
fn the_release_check_reads_whole_permission_names() {
    // The positive first: the loop the step has today names INTERNET as a word, and a name that is
    // only the start of another one (`android.permission.INTER`) is not a word of it.
    let checked = permissions_checked_on_the_apk();
    assert!(checked.iter().any(|p| p == "android.permission.INTERNET"), "{checked:?}");
    assert!(!checked.iter().any(|p| p == "android.permission.INTER"), "{checked:?}");
}

// ── No foreground service ───────────────────────────────────────────────────────────────────────

/// What makes a manifest declare a foreground service: one of its permissions (the general one or a
/// typed variant, `_SPECIAL_USE`, `_DATA_SYNC`…) or a `<service>` with a type. Read as live tags, so
/// the prose that explains why there is none does not count as one.
fn foreground_service_declarations(manifest: &str) -> Vec<String> {
    let mut found: Vec<String> =
        declared_permissions(manifest).into_iter().filter(|p| p.starts_with(FOREGROUND_SERVICE)).collect();
    if without_comments(manifest).contains("android:foregroundServiceType") {
        found.push("android:foregroundServiceType".to_string());
    }
    found
}

#[test]
fn the_foreground_service_check_catches_what_the_listening_service_declared() {
    // The check has to see the positive before it may certify the negative: the declaration the
    // listening service had, and a commented-out copy of it, which declares nothing.
    let declared = r#"<manifest>
        <uses-permission android:name="android.permission.FOREGROUND_SERVICE" />
        <uses-permission android:name="android.permission.FOREGROUND_SERVICE_SPECIAL_USE" />
        <application>
            <service android:name="com.erplora.android.NoticeListeningService"
                android:exported="false" android:foregroundServiceType="specialUse" />
        </application>
    </manifest>"#;
    assert_eq!(
        foreground_service_declarations(declared),
        [
            "android.permission.FOREGROUND_SERVICE",
            "android.permission.FOREGROUND_SERVICE_SPECIAL_USE",
            "android:foregroundServiceType",
        ]
    );
    let commented = format!("<manifest><!-- {declared} --></manifest>");
    assert!(foreground_service_declarations(&commented).is_empty());
}

#[test]
fn no_manifest_declares_a_foreground_service() {
    let plugin = fs::read_to_string(plugin_manifest_path()).expect("the plugin manifest");
    for (label, manifest) in [("gen/android", APP_MANIFEST), ("plugin", plugin.as_str())] {
        let found = foreground_service_declarations(manifest);
        assert!(
            found.is_empty(),
            "the {label} manifest declares a foreground service: {found:?}. Google Play refuses \
             every build with one until Play Console has its declaration, with a video of it \
             running; the app keeps the screen on while it is open instead"
        );
    }
}

/// How the release step refuses a foreground service on the APK: `aapt2 dump permissions` prints
/// `uses-permission: name='…'`, and the name is a prefix so the typed variants are refused too.
const REFUSE_FOREGROUND_SERVICE: &str =
    r#"if grep -q "name='android.permission.FOREGROUND_SERVICE" <<<"$PERMISSIONS"; then"#;

#[test]
fn the_release_build_refuses_an_apk_that_declares_a_foreground_service() {
    // The source manifests are not the whole story: the merger folds in every library the app
    // links, and the manifest Google Play reads is the merged one, inside the APK.
    let checked = permissions_checked_on_the_apk();
    assert!(
        !checked.iter().any(|p| p.starts_with(FOREGROUND_SERVICE)),
        "the release job still REQUIRES a foreground-service permission on the APK: {checked:?}"
    );
    let refusal = hardware_check_step()
        .split(REFUSE_FOREGROUND_SERVICE)
        .nth(1)
        .and_then(|rest| rest.split("\n          fi\n").next())
        .expect(
            "the release job never refuses an APK that declares a foreground service, so one would \
             reach Google Play and stop the release there",
        );
    assert!(
        refusal.contains("exit 1"),
        "the release job sees a foreground service on the APK and publishes it anyway"
    );
}
