//! Chores, an app made with Coil.

pub mod controllers;
pub mod models;
pub mod page;
pub mod views;

use controllers::chores;

coil::routes! {
    get  "/"                       => chores::index;
    post "/chores"                 => chores::store;
    post "/chores/{chore}/toggle"  => chores::toggle;
    post "/chores/{chore}/delete"  => chores::destroy;
    get  "/api/chores"             => chores::api_index;
}

fn main() {
    coil::App::new(routes()).run();
}
