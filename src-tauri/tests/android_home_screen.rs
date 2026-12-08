//! Guard on Android being able to use ERPlora as the home screen of a prepared tablet (app#126).
//!
//! Android opens the home screen when the tablet starts and opens it again after the home app is
//! updated, so a tablet whose home screen is ERPlora starts in the till without any permission or
//! background service. Android only offers an activity as home screen when one of its intent
//! filters takes the MAIN action with the HOME category, and DEFAULT too, because the system
//! resolves the home screen as a default activity.
//!
//! The filter sits on an alias of `MainActivity` that ships disabled: a copy installed from the
//! store is never offered as home screen, so Android never asks its owner which one to use. The
//! preparation script (`scripts/prepare-tablet.sh`) switches the alias on over USB.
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
            "MainActivity itself takes the HOME intent: every copy installed from the store is \
             offered as home screen, and Android may ask its owner which one to use",
        );
    }
    None
}

fn home_screen_alias_fault(manifest: &str) -> Option<&'static str> {
    let Some(alias) = element(manifest, "activity-alias", HOME_SCREEN) else {
        return Some(
            "there is no HomeScreen alias: the preparation script has nothing to switch on",
        );
    };
    let tag = opening_tag(alias);
    if !tag.contains(&format!("android:targetActivity=\"{MAIN_ACTIVITY}\"")) {
        return Some("the HomeScreen alias does not open MainActivity");
    }
    if !answers(alias, &[HOME, DEFAULT]) {
        return Some(
            "the HomeScreen alias takes no MAIN intent with the HOME and DEFAULT categories: \
             switched on, Android still does not offer ERPlora as home screen",
        );
    }
    if !tag.contains("android:enabled=\"false\"") {
        return Some(
            "the HomeScreen alias is enabled from the start: every copy installed from the store is \
             offered as home screen",
        );
    }
    None
}

/// What keeps a prepared tablet from starting in ERPlora, or makes the store copy ask about it.
fn home_screen_fault(manifest: &str) -> Option<&'static str> {
    let manifest = without_comments(manifest);
    main_activity_fault(&manifest).or_else(|| home_screen_alias_fault(&manifest))
}

#[test]
fn a_prepared_tablet_can_use_erplora_as_its_home_screen() {
    assert_eq!(home_screen_fault(APP_MANIFEST), None);
}

#[test]
fn a_home_screen_android_would_not_offer_or_would_always_offer_is_a_fault() {
    let launcher = r#"<intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.LAUNCHER" />
            </intent-filter>"#;
    let home = r#"<intent-filter>
                <action android:name="android.intent.action.MAIN" />
                <category android:name="android.intent.category.HOME" />
                <category android:name="android.intent.category.DEFAULT" />
            </intent-filter>"#;
    let alias_tag = r#"<activity-alias android:name=".HomeScreen"
            android:targetActivity=".MainActivity" android:enabled="false" android:exported="true">"#;
    let manifest = |main: &str, alias_tag: &str, alias: &str| {
        format!(
            "<manifest><application>\n\
             <activity android:name=\".MainActivity\" android:exported=\"true\">{main}</activity>\n\
             {alias_tag}{alias}</activity-alias>\n\
             </application></manifest>"
        )
    };
    assert_eq!(
        home_screen_fault(&manifest(launcher, alias_tag, home)),
        None,
        "the guard must accept the launcher on MainActivity and HOME on a disabled alias"
    );

    for (how, source) in [
        (
            "HOME on MainActivity too",
            manifest(&format!("{launcher}{home}"), alias_tag, home),
        ),
        (
            "the alias enabled",
            manifest(launcher, &alias_tag.replace("\"false\"", "\"true\""), home),
        ),
        (
            "the alias without its enabled flag",
            manifest(
                launcher,
                &alias_tag.replace(" android:enabled=\"false\"", ""),
                home,
            ),
        ),
        (
            "the alias filter commented out",
            manifest(launcher, alias_tag, &format!("<!-- {home} -->")),
        ),
        (
            "the alias without DEFAULT",
            manifest(launcher, alias_tag, &home.replace(DEFAULT, "")),
        ),
        (
            "the alias opening another activity",
            manifest(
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
            manifest(launcher, "<activity-alias android:name=\".Other\">", home),
        ),
        (
            "HOME instead of the launcher icon",
            manifest(home, alias_tag, home),
        ),
        (
            "no MainActivity",
            manifest(launcher, alias_tag, home).replace("name=\".MainActivity\"", "name=\".Gone\""),
        ),
    ] {
        assert!(
            home_screen_fault(&source).is_some(),
            "the guard let this through: {how}"
        );
    }
}
