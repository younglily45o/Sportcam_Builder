use super::*;
use std::collections::BTreeMap;

/// Publish all declared translations, including fixed-language labels.
pub(super) fn export(language: Option<&Value>, dir: &Path) -> Result<()> {
    let mut c = String::from("#include \"builder_ui.h\"\n#include <string.h>\n");
    let empty = Value::Null;
    let data = language.unwrap_or(&empty);
    let ids = array(data, "string id")?;
    let languages = array(data, "languages")?;
    let font_rows = array(data, "font names")?;
    let mut codes = BTreeMap::new();
    let mut ids_seen = BTreeSet::new();
    c.push_str("static const char *const ids[] = {\n");
    for id in ids {
        let id = id.as_str().context("language ID must be a string")?;
        ensure!(ids_seen.insert(id), "duplicate language ID {id:?}");
        writeln!(c, "    {},", literal(id)?)?;
    }
    c.push_str("    NULL\n};\n");
    for (i, entry) in languages.iter().enumerate() {
        let obj = entry.as_object().context("expected language map")?;
        ensure!(obj.len() == 1, "each language record must have one key");
        let (code, values) = obj.iter().next().unwrap();
        ensure!(
            codes.insert(code.as_str(), i).is_none(),
            "duplicate language {code:?}"
        );
        let values = values.as_array().context("expected translations")?;
        ensure!(
            values.len() == ids.len(),
            "language {code:?} has {} strings for {} IDs",
            values.len(),
            ids.len()
        );
        writeln!(c, "static const char *const strings_{i}[] = {{")?;
        for s in values {
            writeln!(
                c,
                "    {},",
                literal(s.as_str().context("translation must be text")?)?
            )?;
        }
        c.push_str("    NULL\n};\n");
        writeln!(c, "static const char *const fonts_{i}[] = {{")?;
        let row = font_rows
            .get(i)
            .map(|v| v.as_array().context("expected font name row"))
            .transpose()?;
        for font in row.into_iter().flatten() {
            writeln!(
                c,
                "    {},",
                literal(font.as_str().context("font name must be text")?)?
            )?;
        }
        c.push_str("    NULL\n};\n");
    }
    c.push_str("static const struct { const char *code; const char *const *strings; const char *const *fonts; unsigned font_count; } languages[] = {\n");
    for (code, i) in &codes {
        writeln!(
            c,
            "    {{ {}, strings_{i}, fonts_{i}, sizeof(fonts_{i})/sizeof(fonts_{i}[0])-1 }},",
            literal(code)?
        )?;
    }
    c.push_str("    {NULL, NULL, NULL, 0}\n};\nstatic const char *effective(const char *lang, const char *id) {\n    (void)id;\n");
    for row in array(data, "fixed language string id")? {
        for (id, code) in row.as_object().context("invalid fixed language mapping")? {
            let code = code.as_str().context("invalid fixed language name")?;
            ensure!(
                codes.contains_key(code) && ids_seen.contains(id.as_str()),
                "unknown fixed language mapping {id} -> {code}"
            );
            writeln!(
                c,
                "    if (id && strcmp(id, {}) == 0) return {};",
                literal(id)?,
                literal(code)?
            )?;
        }
    }
    let first = languages
        .first()
        .and_then(|l| l.as_object()?.keys().next())
        .map(String::as_str)
        .unwrap_or("");
    writeln!(c, "    return lang ? lang : {};\n}}", literal(first)?)?;
    c.push_str(
        r#"
const char *builder_text(const char *lang, const char *id, const char *fallback) {
    if (!id) return fallback;
    lang = effective(lang, id);
    for (unsigned i = 0; languages[i].code; ++i) {
        if (strcmp(languages[i].code, lang) != 0) continue;
        for (unsigned j = 0; ids[j]; ++j)
            if (strcmp(ids[j], id) == 0) return languages[i].strings[j];
    }
    return fallback;
}
const char *builder_language_font(const char *lang, const char *id, unsigned type) {
    lang = effective(lang, id);
    for (unsigned i = 0; languages[i].code; ++i)
        if (type < languages[i].font_count && strcmp(languages[i].code, lang) == 0)
            return languages[i].fonts[type];
    return NULL;
}
"#,
    );
    fs::write(dir.join("languages.c"), c)?;
    Ok(())
}
