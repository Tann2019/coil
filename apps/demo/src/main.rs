//! Den, a log of snake sightings. It shows what an app made with Coil looks like.

pub mod controllers;
pub mod models;
pub mod page;
pub mod views;

use controllers::{auth, pages, sightings};

coil::routes! {
    get  "/"                           => pages::home;
    get  "/break-it"                   => pages::break_it;
    post "/break-it"                   => pages::break_it;
    get  "/under-the-hood"             => pages::under_the_hood;

    get  "/sightings"                  => sightings::index;
    get  "/sightings/create"           => sightings::create, [Auth];
    post "/sightings"                  => sightings::store, [Auth];
    get  "/sightings/{sighting}"       => sightings::show;
    get  "/sightings/{sighting}/edit"  => sightings::edit, [Auth];
    post "/sightings/{sighting}"       => sightings::update, [Auth];
    post "/sightings/{sighting}/delete" => sightings::delete, [Auth];

    get  "/login"                      => auth::show_login, [Guest];
    post "/login"                      => auth::login, [Guest];
    get  "/register"                   => auth::show_register, [Guest];
    post "/register"                   => auth::register, [Guest];
    post "/logout"                     => auth::logout, [Auth];
}

fn main() {
    coil::App::new(routes()).run();
}
