//! Polls, an app made with Coil.

pub mod controllers;
pub mod models;
pub mod page;
pub mod views;

use controllers::polls;

coil::routes! {
    get  "/"                     => polls::index;
    get  "/polls/create"         => polls::create;
    post "/polls"                => polls::store;
    get  "/polls/{poll}"         => polls::show;
    post "/polls/{poll}/vote"    => polls::vote;
    get  "/polls/{poll}/results" => polls::results;
}

fn main() {
    coil::App::new(routes()).run();
}
