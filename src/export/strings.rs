use super::*;

/// Validate the language matrix before publishing the plugin's resource tables.
pub(super) fn validate(language: Option<&Value>) -> Result<()> {
    let Some(data) = language else {
        return Ok(());
    };
    let mut ids = BTreeSet::new();
    for id in array(data, "string id")? {
        let id = id.as_str().context("language ID must be a string")?;
        ensure!(ids.insert(id), "duplicate language ID {id:?}");
    }
    let mut codes = BTreeSet::new();
    for entry in array(data, "languages")? {
        let obj = entry.as_object().context("expected language map")?;
        ensure!(obj.len() == 1, "each language record must have one key");
        let (code, values) = obj.iter().next().unwrap();
        ensure!(codes.insert(code.as_str()), "duplicate language {code:?}");
        let values = values.as_array().context("expected translations")?;
        ensure!(
            values.len() == ids.len(),
            "language {code:?} has {} strings for {} IDs",
            values.len(),
            ids.len()
        );
    }
    for row in array(data, "font names")? {
        for font in row.as_array().context("expected font name row")? {
            ensure!(font.is_string(), "font name must be text");
        }
    }
    for row in array(data, "fixed language string id")? {
        for (id, code) in row.as_object().context("invalid fixed language mapping")? {
            let code = code.as_str().context("invalid fixed language name")?;
            ensure!(
                codes.contains(code) && ids.contains(id.as_str()),
                "unknown fixed language mapping {id} -> {code}"
            );
        }
    }
    Ok(())
}
