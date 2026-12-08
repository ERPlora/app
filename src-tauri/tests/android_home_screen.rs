//! Guard on Android being able to use ERPlora as the tablet's home screen (app#126).
//!
//! Android opens the home screen when the tablet starts and opens it again after the home app is
//! updated, so a tablet whose home screen is ERPlora starts in the till without any permission or
//! background service. Android only offers an activity as home screen when one of its intent
//! filters takes the MAIN action with the HOME category, and DEFAULT too, because the system
//! resolves the home screen as a default activity.
//!
//! The filter lives in the generated manifest, which `cargo tauri android init` rewrites from
//! Tauri's template when the file is missing; nothing else would notice it gone.

mod xml;

use xml::without_comments;

const APP_MANIFEST: &str = include_str!("../gen/android/app/src/main/AndroidManifest.xml");

const MAIN_ACTIVITY: &str = ".MainActivity";
const MAIN: &str = "android.intent.action.MAIN";
const HOME: &str = "android.intent.category.HOME";
const DEFAULT: &str = "android.intent.category.DEFAULT";
const LAUNCHER: &str = "android.intent.category.LAUNCHER";

/// The body of the `<activity>` named `name`, up to its closing tag.
fn activity<'a>(manifest: &'a str, name: &str) -> Option<&'a str> {
    let named = format!("android:name=\"{name}\"");
    manifest
        .split("<activity")
        .skip(1)
        .map(|body| body.split("</activity>").next().unwrap_or(body))
        .find(|body| body.split('>').next().is_some_and(|tag| tag.contains(&named)))
}

fn intent_filters(activity: &str) -> impl Iterator<Item = &str> {
    activity
        .split("<intent-filter")
        .skip(1)
        .map(|body| body.split("</intent-filter>").next().unwrap_or(body))
}

fn declares(filter: &str, tag: &str, name: &str) -> bool {
    filter.contains(&format!("<{tag} android:name=\"{name}\""))
}

/// Whether `activity` has an intent filter with the MAIN action and every one of `categories`.
fn answers(activity: &str, categories: &[&str]) -> bool {
    intent_filters(activity).any(|filter| {
        declares(filter, "action", MAIN)
            && categories.iter().all(|category| declares(filter, "category", category))
    })
}

/// What keeps Android from offering ERPlora as home screen, or from listing it among the apps.
fn home_screen_fault(manifest: &str) -> Option<&'static str> {
    let manifest = without_comments(manifest);
    let Some(main) = activity(&manifest, MAIN_ACTIVITY) else {
        return Some("the manifest has no MainActivity");
    };
    if !answers(main, &[HOME, DEFAULT]) {
        return Some(
            "MainActivity takes no MAIN intent with the HOME and DEFAULT categories: Android does \
             not offer ERPlora as home screen, and a prepared tablet starts on Android's launcher",
        );
    }
    if !answers(main, &[LAUNCHER]) {
        return Some(
            "MainActivity takes no MAIN intent with the LAUNCHER category: the app is no longer \
             listed among the device's apps",
        );
    }
    None
}

#[test]
fn android_can_use_erplora_as_the_home_screen() {
    assert_eq!(home_screen_fault(APP_MANIFEST), None);
}

#[test]
fn a_home_filter_android_would_not_offer_is_a_fault() {
    let launcher = r#"<intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>"#;
    let home = r#"<intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.HOME" />
                <category android:name="android.intent.category.DEFAULT" />
            </intent-filter>"#;
    let manifest = |main: &str, other: &str| {
        format!(
            "<manifest><application>\n\
             <activity android:name=\".MainActivity\" android:exported=\"true\">{main}</activity>\n\
             <activity android:name=\".Other\" android:exported=\"true\">{other}</activity>\n\
             </application></manifest>"
        )
    };
    assert_eq!(
        home_screen_fault(&manifest(&format!("{launcher}{home}"), "")),
        None,
        "the guard must accept a MainActivity with both filters"
    );

    for (how, source) in [
        ("commented out", manifest(&format!("{launcher}<!-- {home} -->"), "")),
        (
            "without DEFAULT",
            manifest(&format!("{launcher}{}", home.replace(DEFAULT, "")), ""),
        ),
        ("on another activity", manifest(launcher, home)),
        ("instead of the launcher icon", manifest(home, "")),
        ("no MainActivity at all", manifest("", "").replace(MAIN_ACTIVITY, ".Gone")),
    ] {
        assert!(home_screen_fault(&source).is_some(), "the guard let this through: {how}");
    }
}
