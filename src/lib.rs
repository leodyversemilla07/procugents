#![recursion_limit = "256"]
mod ai;
mod analysis;
mod app;
mod config;
mod console;
mod dashboard;
mod http;
mod protocols;
mod routes;
mod rules;
mod sources;
pub mod testing;
mod tools;

pub use app::configure;
