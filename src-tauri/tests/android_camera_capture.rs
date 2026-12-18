//! Guard on a page's photo field opening the camera inside the Android app.
//!
//! wry's WebView client already answers `<input type="file" accept="image/*" capture>` with the
//! device's camera app (`MediaStore.ACTION_IMAGE_CAPTURE`), writing the photo through the app's
//! `FileProvider`. Before launching it, it asks Android which app takes photos, and from Android 11
//! that answer only names the apps the manifest declares it looks for: without the query the camera
//! is never found and the field opens the photo picker instead, with no error anywhere.

mod common;
mod xml;

use common::read;
use xml::{opening_tag, without_comments};

const PLUGIN_MANIFEST: &str =
    include_str!("../../crates/tauri-plugin-erplora-android/android/src/main/AndroidManifest.xml");
const FILE_PATHS: &str = "src-tauri/gen/android/app/src/main/res/xml/file_paths.xml";
const IMAGE_CAPTURE: &str = "android:name=\"android.media.action.IMAGE_CAPTURE\"";

/// The live `<queries>` blocks of a manifest.
fn queries(manifest: &str) -> Vec<String> {
    without_comments(manifest)
        .split("<queries>")
        .skip(1)
        .map(|rest| rest.split("</queries>").next().unwrap_or(rest).to_owned())
        .collect()
}

/// The opening tags of `tag` in an XML file, without its comments.
fn opening_tags(xml: &str, tag: &str) -> Vec<String> {
    without_comments(xml)
        .split(&format!("<{tag} "))
        .skip(1)
        .map(|rest| opening_tag(rest).to_owned())
        .collect()
}

#[test]
fn the_app_can_see_the_camera_app() {
    assert!(
        queries(PLUGIN_MANIFEST).iter().any(|block| block.contains(IMAGE_CAPTURE)),
        "the plugin manifest does not query android.media.action.IMAGE_CAPTURE: a photo field opens the photo picker"
    );
}

#[test]
fn a_commented_out_query_does_not_count() {
    let commented = format!("<manifest><queries><!-- <intent><action {IMAGE_CAPTURE} /></intent> --></queries></manifest>");
    assert!(!queries(&commented).iter().any(|block| block.contains(IMAGE_CAPTURE)));
}

#[test]
fn the_provider_reaches_where_the_camera_writes_the_photo() {
    // wry writes the photo to `getExternalFilesDir(DIRECTORY_PICTURES)`, under external storage;
    // a provider path that does not cover it makes `getUriForFile` throw, and wry falls back to the
    // photo picker just as silently.
    let paths = read(FILE_PATHS);
    let whole_external = opening_tags(&paths, "external-path").iter().any(|tag| tag.contains("path=\".\""));
    let app_files = opening_tags(&paths, "external-files-path")
        .iter()
        .any(|tag| tag.contains("path=\".\"") || tag.contains("path=\"Pictures"));
    assert!(whole_external || app_files, "file_paths.xml no longer covers the app's external pictures: {paths}");
}
