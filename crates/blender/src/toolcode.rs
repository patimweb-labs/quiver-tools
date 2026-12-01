// SPDX-License-Identifier: GPL-3.0-or-later
//
// Portierung von Blender Lab `blender_mcp` (Blender Authors), GPL-3.0-or-later.

//! Das Python, das in Blender läuft – **unverändert** aus der Vorlage
//! (`mcp/blmcp/tools/*_toolcode.py`, `_template_*.py`, `include_str!`).
//!
//! Zwei Schritte gehören der Vorlage, nicht dem Werkzeug:
//!
//! 1. **Einfügen** – `# @include_begin: _template_x.py` … `# @include_end`
//!    ersetzt den Block durch den Inhalt der Vorlage, so wie
//!    `toolcode_load_from_filepath` es tut. Verschachtelte Blöcke und ein
//!    fehlendes `@include_end` sind Fehler, wie dort.
//! 2. **Aufrufform** – hinten an wird `main(...)` gehängt, und das Ergebnis
//!    wird zu `result` (oder, wenn `main` etwas Aufrufbares liefert, zu
//!    `check_is_finished` für die verzögerte Antwort des Add-ons).
//!
//! Die Parameter setzt [`crate::python::params`] ein; der Platzhalter heißt
//! `__BLMCP_PARAMS__` wie in der Vorlage.

use crate::python;

/// Der Platzhalter für die Parameter im Tool-Skript.
pub const PARAMS_PLATZHALTER: &str = "__BLMCP_PARAMS__";
const INCLUDE_BEGIN: &str = "# @include_begin: ";
const INCLUDE_ENDE: &str = "# @include_end";

/// Die Vorlagen, die in Tool-Skripte eingefügt werden.
fn vorlage(name: &str) -> Option<&'static str> {
    Some(match name {
        "_template_backup_attrs_and_assign_multi.py" => {
            include_str!("code/_template_backup_attrs_and_assign_multi.py")
        }
        "_template_backup_attrs_multi.py" => {
            include_str!("code/_template_backup_attrs_multi.py")
        }
        "_template_deferred_tool_check_for_file_output.py" => {
            include_str!("code/_template_deferred_tool_check_for_file_output.py")
        }
        "_template_image_downscale_to_size_limit.py" => {
            include_str!("code/_template_image_downscale_to_size_limit.py")
        }
        _ => return None,
    })
}

/// Das rohe Tool-Skript einer Vorlagen-Datei (`<name>_toolcode.py`).
pub fn roh(name: &str) -> Option<&'static str> {
    Some(match name {
        "get_blendfile_summary_datablocks" => {
            include_str!("code/get_blendfile_summary_datablocks_toolcode.py")
        }
        "get_blendfile_summary_missing_files" => {
            include_str!("code/get_blendfile_summary_missing_files_toolcode.py")
        }
        "get_blendfile_summary_of_linked_libraries" => {
            include_str!("code/get_blendfile_summary_of_linked_libraries_toolcode.py")
        }
        "get_blendfile_summary_path_info" => {
            include_str!("code/get_blendfile_summary_path_info_toolcode.py")
        }
        "get_blendfile_summary_usage_guess" => {
            include_str!("code/get_blendfile_summary_usage_guess_toolcode.py")
        }
        "get_object_detail_summary" => include_str!("code/get_object_detail_summary_toolcode.py"),
        "get_objects_summary" => include_str!("code/get_objects_summary_toolcode.py"),
        "get_screenshot_of_area_as_image" => {
            include_str!("code/get_screenshot_of_area_as_image_toolcode.py")
        }
        "get_screenshot_of_window_as_image" => {
            include_str!("code/get_screenshot_of_window_as_image_toolcode.py")
        }
        "get_screenshot_of_window_as_json" => {
            include_str!("code/get_screenshot_of_window_as_json_toolcode.py")
        }
        "jump_to_tab_by_name" => include_str!("code/jump_to_tab_by_name_toolcode.py"),
        "jump_to_tab_by_space_type" => include_str!("code/jump_to_tab_by_space_type_toolcode.py"),
        "jump_to_view3d_object_by_name" => {
            include_str!("code/jump_to_view3d_object_by_name_toolcode.py")
        }
        "jump_to_view3d_object_data_by_name" => {
            include_str!("code/jump_to_view3d_object_data_by_name_toolcode.py")
        }
        "render_thumbnail_to_path" => include_str!("code/render_thumbnail_to_path_toolcode.py"),
        "render_viewport_to_path" => include_str!("code/render_viewport_to_path_toolcode.py"),
        _ => return None,
    })
}

/// Die `# @include_begin:`-Blöcke durch die Vorlagen ersetzen.
pub fn einfuegen(roh: &str) -> Result<String, String> {
    let mut ergebnis = String::with_capacity(roh.len());
    let mut ueberspringen = false;
    let mut name = String::new();

    for zeile in roh.split_inclusive('\n') {
        if let Some(rest) = zeile.strip_prefix(INCLUDE_BEGIN) {
            if ueberspringen {
                return Err(format!("Nested {INCLUDE_BEGIN} for {}", name.trim_end()));
            }
            name = rest.trim_end().to_string();
            let inhalt = vorlage(&name).ok_or_else(|| format!("Include file {name} not found"))?;
            ergebnis.push_str(inhalt);
            if !inhalt.is_empty() && !inhalt.ends_with('\n') {
                ergebnis.push('\n');
            }
            ueberspringen = true;
        } else if ueberspringen {
            if zeile.starts_with(INCLUDE_ENDE) {
                ueberspringen = false;
            }
        } else {
            ergebnis.push_str(zeile);
        }
    }
    if ueberspringen {
        return Err(format!("Missing {INCLUDE_ENDE} for {}", name.trim_end()));
    }
    Ok(ergebnis)
}

/// Die Aufrufform hinten anhängen (`toolcode_wrap_with_calling_convention`).
pub fn mit_aufrufform(toolcode: &str, ergebnis_nutzen: bool) -> String {
    let aufruf = format!("main({PARAMS_PLATZHALTER})");
    let fuss = if ergebnis_nutzen {
        format!(
            "\n_rv = {aufruf}\n\
             if callable(_rv):\n\
             \x20   check_is_finished = _rv\n\
             \x20   result = {{}}\n\
             else:\n\
             \x20   result = _rv._asdict()\n"
        )
    } else {
        format!("\nresult = {aufruf}\n")
    };
    format!("{toolcode}{fuss}")
}

/// Die Parameter in ein fertiges Tool-Skript einsetzen.
pub fn mit_parametern(toolcode: &str, parameter: Option<&str>) -> String {
    toolcode.replace(
        PARAMS_PLATZHALTER,
        &parameter
            .map(str::to_string)
            .unwrap_or_else(|| "None".into()),
    )
}

/// Das fertige Skript für ein Werkzeug: eingefügt, mit Aufrufform, mit
/// Parametern.
///
/// `_for_cli`-Werkzeuge teilen sich das Tool-Skript ihres Gegenstücks – im
/// Original liegt es unter demselben Dateinamen (`…_toolcode.py`).
pub fn skript(name: &str, werte: Option<&[(&str, python::Wert)]>) -> Option<String> {
    let basis = name.strip_suffix("_for_cli").unwrap_or(name);
    let roh = roh(basis)?;
    let eingefuegt = einfuegen(roh).ok()?;
    let mit_fuss = mit_aufrufform(&eingefuegt, true);
    // Ohne Parameter steht `main(None)` im Skript – `Params()` wäre etwas
    // anderes und würde in Blender scheitern.
    let parameter = werte.filter(|werte| !werte.is_empty()).map(python::params);
    Some(mit_parametern(&mit_fuss, parameter.as_deref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jede_vorlagen_datei_ist_eingebettet() {
        for name in [
            "get_blendfile_summary_datablocks",
            "get_blendfile_summary_missing_files",
            "get_blendfile_summary_of_linked_libraries",
            "get_blendfile_summary_path_info",
            "get_blendfile_summary_usage_guess",
            "get_object_detail_summary",
            "get_objects_summary",
            "get_screenshot_of_area_as_image",
            "get_screenshot_of_window_as_image",
            "get_screenshot_of_window_as_json",
            "jump_to_tab_by_name",
            "jump_to_tab_by_space_type",
            "jump_to_view3d_object_by_name",
            "jump_to_view3d_object_data_by_name",
            "render_thumbnail_to_path",
            "render_viewport_to_path",
        ] {
            let text = roh(name).unwrap_or_else(|| panic!("{name} fehlt"));
            assert!(
                text.starts_with("# SPDX-FileCopyrightText: 2026 Blender Authors"),
                "{name}"
            );
            assert!(
                text.contains("SPDX-License-Identifier: GPL-3.0-or-later"),
                "{name}"
            );
            // Jedes Skript definiert `main` und hat einen Einsprung.
            assert!(text.contains("def main("), "{name}");
        }
    }

    /// Der Block ist danach weg, sein Inhalt steht da – wie in der Vorlage.
    #[test]
    fn der_include_block_wird_durch_die_vorlage_ersetzt() {
        let text = einfuegen(roh("render_thumbnail_to_path").unwrap()).unwrap();
        assert!(!text.contains("@include_begin"), "{text}");
        assert!(!text.contains("@include_end"), "{text}");
        // Aus `_template_backup_attrs_and_assign_multi.py`.
        assert!(text.contains("contextlib.contextmanager"), "{text}");
        // Aus `_template_deferred_tool_check_for_file_output.py`.
        assert!(text.contains("check_is_finished"), "{text}");
    }

    #[test]
    fn jede_eingebettete_vorlage_wird_wirklich_benutzt() {
        // Eine Vorlage, die niemand einfügt, wäre toter Ballast.
        let mut benutzt = std::collections::BTreeSet::new();
        for (name, _) in [
            ("get_blendfile_summary_datablocks", ()),
            ("get_blendfile_summary_missing_files", ()),
            ("get_blendfile_summary_of_linked_libraries", ()),
            ("get_blendfile_summary_path_info", ()),
            ("get_blendfile_summary_usage_guess", ()),
            ("get_object_detail_summary", ()),
            ("get_objects_summary", ()),
            ("get_screenshot_of_area_as_image", ()),
            ("get_screenshot_of_window_as_image", ()),
            ("get_screenshot_of_window_as_json", ()),
            ("jump_to_tab_by_name", ()),
            ("jump_to_tab_by_space_type", ()),
            ("jump_to_view3d_object_by_name", ()),
            ("jump_to_view3d_object_data_by_name", ()),
            ("render_thumbnail_to_path", ()),
            ("render_viewport_to_path", ()),
        ] {
            for zeile in roh(name).unwrap().lines() {
                if let Some(rest) = zeile.strip_prefix(INCLUDE_BEGIN) {
                    benutzt.insert(rest.trim().to_string());
                }
            }
        }
        assert_eq!(
            benutzt,
            [
                "_template_backup_attrs_and_assign_multi.py",
                "_template_deferred_tool_check_for_file_output.py",
                "_template_image_downscale_to_size_limit.py",
            ]
            .map(str::to_string)
            .into_iter()
            .collect()
        );
    }

    #[test]
    fn ein_fehlendes_ende_ist_ein_fehler() {
        let text = format!("a\n{INCLUDE_BEGIN}_template_backup_attrs_multi.py\nb\n");
        let fehler = einfuegen(&text).unwrap_err();
        assert!(fehler.contains("Missing"), "{fehler}");
        assert!(
            fehler.contains("_template_backup_attrs_multi.py"),
            "{fehler}"
        );
    }

    #[test]
    fn eine_unbekannte_vorlage_ist_ein_fehler() {
        let text = format!("a\n{INCLUDE_BEGIN}_template_gibtsnicht.py\n{INCLUDE_ENDE}\n");
        let fehler = einfuegen(&text).unwrap_err();
        assert!(fehler.contains("_template_gibtsnicht.py"), "{fehler}");
    }

    #[test]
    fn die_aufrufform_haengt_main_und_das_ergebnis_an() {
        let text = mit_aufrufform("x = 1\n", true);
        assert!(text.starts_with("x = 1\n"));
        assert!(text.contains("main(__BLMCP_PARAMS__)"), "{text}");
        assert!(text.contains("check_is_finished"), "{text}");
        assert!(text.contains("_rv._asdict()"), "{text}");

        let ohne = mit_aufrufform("x = 1\n", false);
        assert!(
            ohne.ends_with("result = main(__BLMCP_PARAMS__)\n"),
            "{ohne}"
        );
        assert!(!ohne.contains("check_is_finished"), "{ohne}");
    }

    #[test]
    fn ohne_parameter_steht_none_im_aufruf() {
        let skript = skript("get_objects_summary", None).unwrap();
        assert!(
            skript.contains("main(None)"),
            "{}",
            &skript[..200.min(skript.len())]
        );
        assert!(!skript.contains(PARAMS_PLATZHALTER));
    }

    #[test]
    fn die_parameter_stehen_als_params_im_skript() {
        use crate::python::Wert;
        let skript = skript(
            "jump_to_view3d_object_by_name",
            Some(&[
                ("name", Wert::Text("Cube".into())),
                ("allow_edits", Wert::Wahr(false)),
            ]),
        )
        .unwrap();
        assert!(skript.contains("main(Params(name='Cube', allow_edits=False))"));
    }

    /// Die `_for_cli`-Werkzeuge nehmen dasselbe Tool-Skript wie ihr Gegenstück.
    #[test]
    fn ein_for_cli_werkzeug_findet_das_skript_seines_gegenstuecks() {
        for name in [
            "get_blendfile_summary_datablocks",
            "get_blendfile_summary_missing_files",
            "get_blendfile_summary_of_linked_libraries",
            "get_blendfile_summary_path_info",
            "get_blendfile_summary_usage_guess",
        ] {
            let ohne = skript(name, None).expect(name);
            let mit = skript(&format!("{name}_for_cli"), None)
                .unwrap_or_else(|| panic!("{name}_for_cli"));
            assert_eq!(ohne, mit, "{name}");
        }
    }

    /// Eine leere Parameterliste ergibt `main(None)`, nicht `main(Params())`.
    #[test]
    fn eine_leere_parameterliste_ergibt_none() {
        let ohne = skript("get_objects_summary", None).unwrap();
        let leer = skript("get_objects_summary", Some(&[])).unwrap();
        assert!(leer.contains("main(None)"), "{}", &leer[leer.len() - 200..]);
        assert_eq!(ohne, leer);
    }
}
