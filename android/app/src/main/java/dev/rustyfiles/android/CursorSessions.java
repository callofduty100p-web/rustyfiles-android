package dev.rustyfiles.android;

import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Open listing cursors by session id, safe for use from several native threads.
 * A cursor is only touched while holding its own entry, so one listing never
 * blocks another, and close waits for that cursor's page in progress.
 */
final class CursorSessions<T extends AutoCloseable> {
    interface Use<T, R> { R apply(T value); }

    private static final class Entry<T> {
        final T value;
        boolean closed;
        Entry(T value) { this.value = value; }
    }

    private final ConcurrentHashMap<Long, Entry<T>> open = new ConcurrentHashMap<>();
    private final AtomicLong next = new AtomicLong(1);

    long add(T value) {
        long id = next.getAndIncrement();
        open.put(id, new Entry<>(value));
        return id;
    }

    <R> R use(long id, Use<T, R> use) {
        Entry<T> entry = open.get(id);
        if (entry == null) throw new IllegalStateException("unknown SAF session");
        synchronized (entry) {
            if (entry.closed) throw new IllegalStateException("closed SAF session");
            return use.apply(entry.value);
        }
    }

    /** Closes once; unknown and already closed ids are ignored. */
    void close(long id) {
        Entry<T> entry = open.remove(id);
        if (entry == null) return;
        synchronized (entry) {
            entry.closed = true;
            try {
                entry.value.close();
            } catch (Exception ignored) {
                // Nothing useful can be done with a cursor that fails to close.
            }
        }
    }

    int size() { return open.size(); }
}
