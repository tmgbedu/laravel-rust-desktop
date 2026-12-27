import { Head, router, useForm } from '@inertiajs/react';
import type { SubmitEvent } from 'react';

interface Todo {
    id: number;
    title: string;
    completed: boolean;
}

export default function Todos({ todos }: { todos: Todo[] }) {
    const form = useForm({ title: '' });
    const remaining = todos.filter((todo) => !todo.completed).length;

    function add(event: SubmitEvent) {
        event.preventDefault();
        form.post('/todos', { onSuccess: () => form.reset() });
    }

    return (
        <>
            <Head title="Todos" />

            <main className="mx-auto min-h-screen max-w-xl px-6 py-12 text-zinc-900 dark:text-zinc-100">
                <header className="mb-6 flex items-baseline justify-between">
                    <h1 className="text-2xl font-semibold">Todos</h1>
                    <p className="text-sm text-zinc-500 dark:text-zinc-400">{remaining} left</p>
                </header>

                <form onSubmit={add} className="mb-6">
                    <div className="flex gap-2">
                        <input
                            value={form.data.title}
                            onChange={(event) => form.setData('title', event.target.value)}
                            aria-label="New todo"
                            aria-invalid={Boolean(form.errors.title)}
                            aria-describedby="title-error"
                            placeholder="What needs doing?"
                            maxLength={255}
                            autoFocus
                            className="min-w-0 flex-1 rounded-md border border-zinc-300 bg-white px-3 py-2 dark:border-zinc-700 dark:bg-zinc-900"
                        />
                        <button
                            disabled={form.processing}
                            className="rounded-md bg-zinc-900 px-4 py-2 font-medium text-white hover:bg-zinc-700 disabled:opacity-50 dark:bg-zinc-100 dark:text-zinc-900 dark:hover:bg-zinc-300"
                        >
                            Add
                        </button>
                    </div>
                    <p id="title-error" role="alert" className="mt-1 text-sm text-red-600 dark:text-red-400">
                        {form.errors.title}
                    </p>
                </form>

                {todos.length === 0 ? (
                    <p className="text-zinc-500 dark:text-zinc-400">Nothing to do yet. Add your first todo above.</p>
                ) : (
                    <ul className="divide-y divide-zinc-200 dark:divide-zinc-800">
                        {todos.map((todo) => (
                            <TodoItem key={todo.id} todo={todo} />
                        ))}
                    </ul>
                )}
            </main>
        </>
    );
}

function TodoItem({ todo }: { todo: Todo }) {
    const url = `/todos/${todo.id}`;

    return (
        <li className="flex items-center gap-3 py-3">
            <label className="flex min-w-0 flex-1 items-center gap-3">
                <input
                    type="checkbox"
                    checked={todo.completed}
                    onChange={() => router.patch(url, { completed: !todo.completed }, { preserveScroll: true })}
                    className="size-4 shrink-0"
                />
                <span className={`min-w-0 break-words ${todo.completed ? 'text-zinc-500 line-through' : ''}`}>
                    {todo.title}
                </span>
            </label>
            <button
                type="button"
                onClick={() => router.delete(url, { preserveScroll: true })}
                aria-label={`Delete ${todo.title}`}
                className="rounded-md px-2 py-1 text-sm text-zinc-500 hover:bg-red-50 hover:text-red-600 dark:hover:bg-red-950 dark:hover:text-red-400"
            >
                Delete
            </button>
        </li>
    );
}
