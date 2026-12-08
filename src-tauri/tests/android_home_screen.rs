//! Guard on Android being able to use ERPlora as the home screen of a prepared tablet (app#126).
//!
//! Android opens the home screen when the tablet starts and opens it again after the home app is
//! updated, so a tablet whose home screen is ERPlora starts in the till without any permission or
//! background service. Android only offers an activity as home screen when one of its intent
//! filters takes the MAIN action with the HOME category, and DEFAULT too, because the system
//! resolves the home screen as a default activity.
//!
//! The filter sits on an alias of `MainActivity` that ships enabled, because Android only lets
//! `adb shell` switch a single component of a test-only build: on a copy signed by Google Play a
//! disabled alias could never be switched on. Every device then lists ERPlora as one more choice
//! among its home apps without changing the one it uses; the preparation script
//! (`scripts/prepare-tablet.sh`) picks it as home screen over USB.
//!
//! All of it lives in the generated manifest, which `cargo tauri android init` rewrites from
//! Tauri's template when the file is missing; nothing else would notice it gone.

mod xml;

use xml::without_comments;

const APP_MANIFEST: &str = include_str!("../gen/android/app/src/main/AndroidManifest.xml");

const MAIN_ACTIVITY: &str = ".MainActivity";
const HOME_SCREEN: &str = ".HomeScreen";
const MAIN: &str = "android.intent.action.MAIN";
const HOME: &str = "android.intent.category.HOME";
const DEFAULT: &str = "android.intent.category.DEFAULT";
const LAUNCHER: &str = "android.intent.category.LAUNCHER";

/// The body of the `tag` element named `name`, its opening tag included, up to its closing tag.
fn element<'a>(manifest: &'a str, tag: &str, name: &str) -> Option<&'a str> {
    let named = format!("android:name=\"{name}\"");
    let close = format!("</{tag}>");
    manifest
        .split(&format!("<{tag}"))
        .skip(1)
        .filter(|body| body.starts_with(char::is_whitespace))
        .map(|body| body.split(close.as_str()).next().unwrap_or(body))
        .find(|body| opening_tag(body).contains(&named))
}

fn opening_tag(body: &str) -> &str {
    body.split('>').next().unwrap_or(body)
}

fn intent_filters(element: &str) -> impl Iterator<Item = &str> {
    element
        .split("<intent-filter")
        .skip(1)
        .map(|body| body.split("</intent-filter>").next().unwrap_or(body))
}

fn declares(filter: &str, tag: &str, name: &str) -> bool {
    filter.contains(&format!("<{tag} android:name=\"{name}\""))
}

/// Whether `element` has an intent filter with the MAIN action and every one of `categories`.
fn answers(element: &str, categories: &[&str]) -> bool {
    intent_filters(element).any(|filter| {
        declares(filter, "action", MAIN)
            && categories
                .iter()
                .all(|category| declares(filter, "category", category))
    })
}

fn main_activity_fault(manifest: &str) -> Option<&'static str> {
    let Some(main) = element(manifest, "activity", MAIN_ACTIVITY) else {
        return Some("the manifest has no MainActivity");
    };
    if !answers(main, &[LAUNCHER]) {
        return Some(
            "MainActivity takes no MAIN intent with the LAUNCHER category: the app is no longer \
             listed among the device's apps",
        );
    }
    if answers(main, &[HOME]) {
        return Some(
            "MainActivity itself takes the HOME intent as well as the HomeScreen alias: Android \
             lists ERPlora twice among the home apps",
        );
    }
    None
}

fn home_screen_alias_fault(manifest: &str) -> Option<&'static str> {
    let Some(alias) = element(manifest, "activity-alias", HOME_SCREEN) else {
        return Some(
            "there is no HomeScreen alias: the preparation script has no home screen to pick",
        );
    };
    let tag = opening_tag(alias);
    if !tag.contains(&format!("android:targetActivity=\"{MAIN_ACTIVITY}\"")) {
        return Some("the HomeScreen alias does not open MainActivity");
    }
    if !tag.contains("android:exported=\"true\"") {
        return Some(
            "the HomeScreen alias is not exported: Android 12 and later refuse a component with \
             an intent filter that does not declare it, and the home key opens it from outside",
        );
    }
    if !answers(alias, &[HOME, DEFAULT]) {
        return Some(
            "the HomeScreen alias takes no MAIN intent with the HOME and DEFAULT categories: \
             Android does not offer ERPlora as home screen",
        );
    }
    if tag.contains("android:enabled=\"false\"") {
        return Some(
            "the HomeScreen alias ships disabled: on a copy signed by Google Play nothing over USB \
             can switch it on, so the preparation script cannot make ERPlora the home screen",
        );
    }
    None
}

/// What keeps a prepared tablet from starting in ERPlora.
fn home_screen_fault(manifest: &str) -> Option<&'static str> {
    let manifest = without_comments(manifest);
    main_activity_fault(&manifest).or_else(|| home_screen_alias_fault(&manifest))
}

#[test]
fn a_prepared_tablet_can_use_erplora_as_its_home_screen() {
    assert_eq!(home_screen_fault(APP_MANIFEST), None);
}

const LAUNCHER_FILTER: &str = r#"<intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>"#;
const HOME_FILTER: &str = r#"<intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.HOME" />
                <category android:name="android.intent.category.DEFAULT" />
            </intent-filter>"#;
const ALIAS_TAG: &str = r#"<activity-alias android:name=".HomeScreen"
            android:targetActivity=".MainActivity" android:exported="true">"#;

/// A manifest with `main` inside MainActivity and `alias` inside the alias opened by `alias_tag`.
fn sample(main: &str, alias_tag: &str, alias: &str) -> String {
    format!(
        "<manifest><application>\n\
         <activity android:name=\".MainActivity\" android:exported=\"true\">{main}</activity>\n\
         {alias_tag}{alias}</activity-alias>\n\
         </application></manifest>"
    )
}

fn enabled_alias_tag() -> String {
    ALIAS_TAG.replace(
        " android:exported",
        " android:enabled=\"true\" android:exported",
    )
}

#[test]
fn a_home_screen_alias_that_ships_enabled_is_accepted() {
    for (how, source) in [
        (
            "the alias without its enabled flag",
            sample(LAUNCHER_FILTER, ALIAS_TAG, HOME_FILTER),
        ),
        (
            "the alias enabled",
            sample(LAUNCHER_FILTER, &enabled_alias_tag(), HOME_FILTER),
        ),
    ] {
        assert_eq!(
            home_screen_fault(&source),
            None,
            "the guard must accept the launcher on MainActivity and HOME on an alias: {how}"
        );
    }
}

#[test]
fn a_home_screen_android_would_not_offer_or_a_script_could_not_pick_is_a_fault() {
    let (launcher, home, alias_tag) = (LAUNCHER_FILTER, HOME_FILTER, ALIAS_TAG);
    let enabled_tag = enabled_alias_tag();
    for (how, source) in [
        (
            "HOME on MainActivity too",
            sample(&format!("{launcher}{home}"), alias_tag, home),
        ),
        (
            "the alias disabled",
            sample(
                launcher,
                &enabled_tag.replace("\"true\" android:exported", "\"false\" android:exported"),
                home,
            ),
        ),
        (
            "the alias not exported",
            sample(
                launcher,
                &alias_tag.replace("exported=\"true\"", "exported=\"false\""),
                home,
            ),
        ),
        (
            "the alias without its exported flag",
            sample(
                launcher,
                &alias_tag.replace(" android:exported=\"true\"", ""),
                home,
            ),
        ),
        (
            "the alias filter commented out",
            sample(launcher, alias_tag, &format!("<!-- {home} -->")),
        ),
        (
            "the alias without DEFAULT",
            sample(launcher, alias_tag, &home.replace(DEFAULT, "")),
        ),
        (
            "the alias opening another activity",
            sample(
                launcher,
                &alias_tag.replace(
                    "targetActivity=\".MainActivity\"",
                    "targetActivity=\".Other\"",
                ),
                home,
            ),
        ),
        (
            "no alias",
            sample(launcher, "<activity-alias android:name=\".Other\">", home),
        ),
        (
            "HOME instead of the launcher icon",
            sample(home, alias_tag, home),
        ),
        (
            "no MainActivity",
            sample(launcher, alias_tag, home).replace("name=\".MainActivity\"", "name=\".Gone\""),
        ),
    ] {
        assert!(
            home_screen_fault(&source).is_some(),
            "the guard let this through: {how}"
        );
    }
}
