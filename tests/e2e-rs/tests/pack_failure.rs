//! A language module that fails to load (pack-failure.spec.js).
use rustaco_e2e::prelude::*;

e2e!(a_language_module_that_fails_to_load_warns_is_reported_and_set_language_resolves_false, |page| {
    page.site().fail("/syntax-python/");
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    let result = page.eval(
        r#"async () => {
            const rustaco = await import('/rustaco.js');
            const failures = [];
            const off = rustaco.onDidFailLoadLanguage((f) => failures.push({ pack: f.pack, url: f.url, hasError: !!f.error }));
            const model = await rustaco.createModel('x = 1\n');
            const bad = await model.setLanguage('python');
            const good = await model.setLanguage('rust');
            off();
            return { bad, good, failures };
        }"#,
    );
    assert_eq!(result["bad"], json!(false));
    assert_eq!(result["good"], json!(true));
    let failures = result["failures"].as_array().unwrap();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0]["pack"], json!("python"));
    assert!(failures[0]["url"].s().contains("syntax-python/rustaco_syntax_wasm_bg.wasm"));
    assert_eq!(failures[0]["hasError"], json!(true));
    let warned =
        page.warnings().into_iter().filter(|w| w.contains("\"python\"") && w.contains("syntax-python")).count();
    assert_eq!(warned, 1);
});
