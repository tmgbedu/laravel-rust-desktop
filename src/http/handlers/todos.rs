use laravel::inertia::{self, Page, props};
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::models::Todo;

#[laravel::input(fills = Todo)]
#[validate(anyone)]
pub struct StoreTodo {
    #[validate(required, max_length(255))]
    title: String,
}

#[laravel::input(fills = Todo)]
#[validate(anyone)]
pub struct UpdateTodo {
    completed: bool,
}

pub async fn index() -> laravel::Result<Page> {
    let todos = Todo::query().order_by(Todo::id.desc()).get().await?;

    Ok(inertia::render("Todos", props! { todos }))
}

pub async fn store(Valid(input): Valid<StoreTodo>) -> laravel::Result<Redirect> {
    create!(Todo {
        completed: false,
        ..input
    })
    .await?;

    Ok(redirect!(index))
}

pub async fn update(mut todo: Todo, Valid(input): Valid<UpdateTodo>) -> laravel::Result<Redirect> {
    update!(todo { ..input }).await?;

    Ok(redirect!(index))
}

pub async fn destroy(todo: Todo) -> laravel::Result<Redirect> {
    todo.delete().await?;

    Ok(redirect!(index))
}
