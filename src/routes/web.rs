use laravel::prelude::Router;

use crate::http::handlers::pages;

pub fn routes(route: &mut Router) {
    route.get("/", pages::dashboard);
    route.get("/alerts", pages::alerts);
    route.get("/analytics", pages::analytics);
    route.get("/contracts/{id}", pages::contract);
}
