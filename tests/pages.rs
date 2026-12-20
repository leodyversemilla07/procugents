use laravel::testing::prelude::*;

#[laravel::test]
async fn contract_page_receives_the_analysis_id(app: Application) {
    app.get("/contracts/42")
        .header("X-Inertia", "true")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Contract")
        .equals("id", "42");
}

#[laravel::test]
async fn review_pages_render_their_inertia_components(app: Application) {
    for (path, component) in [
        ("/", "Dashboard"),
        ("/alerts", "Alerts"),
        ("/analytics", "Analytics"),
    ] {
        app.get(path)
            .header("X-Inertia", "true")
            .await
            .assert_ok()
            .assert_inertia()
            .component(component);
    }
}
