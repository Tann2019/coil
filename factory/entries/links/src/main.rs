//! Links, an app made with Coil.

pub mod controllers;
pub mod models;
pub mod page;
pub mod views;

use controllers::{accounts, links, pages};

coil::routes! {
    get  "/"                    => pages::home;

    get  "/register"            => accounts::register;
    post "/register"            => accounts::store;
    get  "/login"               => accounts::login;
    post "/login"               => accounts::enter;
    post "/logout"              => accounts::logout;

    get  "/links"               => links::index, [Auth];
    post "/links"               => links::store, [Auth];
    post "/links/{link}/delete" => links::destroy, [Auth];

    get  "/go/{code}"           => links::follow;
}

fn main() {
    coil::App::new(routes()).run();
}
