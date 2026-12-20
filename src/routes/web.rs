use laravel::{
    inertia::{self, props},
    prelude::{Params, Router},
};

use crate::sources;

pub fn routes(route: &mut Router) {
    route.get("/", async || {
        inertia::render("Dashboard", props! { demo => !sources::live() })
    });
    route.get("/alerts", async || inertia::render("Alerts", props! {}));
    route.get("/analytics", async || {
        inertia::render("Analytics", props! {})
    });
    route.get("/contracts/{id}", async |Params(id): Params<i32>| {
        inertia::render("Contract", props! { id => id.to_string() })
    });
}
