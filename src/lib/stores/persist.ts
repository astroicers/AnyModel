import { writable, type Writable } from "svelte/store";

export function persistedWritable<T>(key: string, initial: T): Writable<T> {
  let stored = initial;
  try {
    const raw = localStorage.getItem(key);
    if (raw !== null) stored = JSON.parse(raw);
  } catch {}

  const store = writable<T>(stored);

  store.subscribe((val) => {
    try {
      localStorage.setItem(key, JSON.stringify(val));
    } catch {}
  });

  return store;
}
