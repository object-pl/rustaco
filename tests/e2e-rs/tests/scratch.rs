use rustaco_e2e::prelude::*;

e2e!(scratch, |page| {
    page.goto("/");
    page.wait_for_function("() => window.editor");
    page.eval("() => { window.seen = []; document.addEventListener('mousedown', (e) => window.seen.push([e.clientX, e.clientY, e.screenX, e.screenY])); }");
    for (x, y) in [(100.0, 100.0), (100.5, 100.5), (100.7, 100.2), (180.03, 54.0), (50.25, 60.75)] {
        page.mouse_click(x, y);
    }
    eprintln!("SCRATCH {} {}", page.kind.name(), page.eval("() => window.seen"));
});
