use app::models::Todo;
use laravel::testing::prelude::*;

#[laravel::test]
async fn todos_are_listed_newest_first(app: Application) {
    Todo::factory()
        .state(|todo, _| todo.title("Older"))
        .create()
        .await
        .unwrap();
    Todo::factory()
        .state(|todo, _| todo.title("Newer"))
        .create()
        .await
        .unwrap();

    app.get("/")
        .await
        .assert_inertia()
        .component("Todos")
        .equals("todos.0.title", "Newer")
        .equals("todos.1.title", "Older");
}

#[laravel::test]
async fn a_todo_can_be_added(app: Application) {
    app.post("/todos")
        .json(json!({ "title": "Buy milk" }))
        .await
        .assert_redirect();

    app.assert_database_has("todos", json!({ "title": "Buy milk", "completed": false }))
        .await;
}

#[laravel::test]
async fn a_todo_needs_a_title(app: Application) {
    app.post("/todos")
        .json(json!({ "title": "  " }))
        .await
        .assert_unprocessable();

    app.assert_database_empty("todos").await;
}

#[laravel::test]
async fn a_todo_can_be_completed(app: Application) {
    let todo = Todo::factory().create().await.unwrap();

    app.patch(format!("/todos/{}", todo.id))
        .json(json!({ "completed": true }))
        .await
        .assert_redirect();

    app.assert_database_has("todos", json!({ "id": todo.id, "completed": true }))
        .await;
}

#[laravel::test]
async fn a_todo_can_be_deleted(app: Application) {
    let todo = Todo::factory().create().await.unwrap();

    app.delete(format!("/todos/{}", todo.id)).await.assert_redirect();

    app.assert_model_missing(&todo).await;
}
