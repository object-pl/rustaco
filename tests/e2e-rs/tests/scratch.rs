use rustaco_e2e::prelude::*;

e2e!(scratch, |page| {
    page.goto("/");
    page.wait_for_function("() => window.editor?.ready");
    eprintln!("SCRATCH {} webgl2={} warnings={:?} errors={:?}", page.kind.name(), page.eval("() => !!document.createElement('canvas').getContext('webgl2')"), page.warnings(), page.errors());
    eprintln!("SCRATCH ua {}", page.eval("() => navigator.userAgent"));
});
