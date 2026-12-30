package dev.rustyfiles.android;

import java.util.*;
import java.util.concurrent.*;
import java.util.concurrent.atomic.*;

/** Plain-JVM stress test: javac this with CursorSessions.java, then run it. */
public final class CursorSessionsTest {
    /** Fails on any overlapping or post-close access, like a real Cursor. */
    static final class Fake implements AutoCloseable {
        final AtomicInteger users = new AtomicInteger(), closes = new AtomicInteger();
        int reads;
        String read() {
            check(users.incrementAndGet() == 1, "concurrent access");
            check(closes.get() == 0, "read after close");
            reads++;
            Thread.yield();
            users.decrementAndGet();
            return "ok";
        }
        @Override public void close() {
            check(users.get() == 0, "closed during a read");
            closes.incrementAndGet();
        }
    }

    static void check(boolean ok, String message) {
        if (!ok) throw new AssertionError(message);
    }

    public static void main(String[] args) throws Exception {
        CursorSessions<Fake> sessions = new CursorSessions<>();
        Set<Long> ids = ConcurrentHashMap.newKeySet();
        Queue<Fake> made = new ConcurrentLinkedQueue<>();
        ExecutorService pool = Executors.newFixedThreadPool(8);
        List<Future<?>> tasks = new ArrayList<>();
        for (int t = 0; t < 8; t++) {
            tasks.add(pool.submit(() -> {
                for (int i = 0; i < 500; i++) {
                    Fake fake = new Fake();
                    made.add(fake);
                    long id = sessions.add(fake);
                    check(ids.add(id), "duplicate id");
                    for (long other = Math.max(1, id - 4); other <= id; other++) {
                        try { sessions.use(other, Fake::read); } catch (IllegalStateException gone) { /* expected */ }
                    }
                    sessions.close(id - 2);
                    sessions.close(id - 2);
                }
            }));
        }
        for (Future<?> task : tasks) task.get(60, TimeUnit.SECONDS);
        pool.shutdown();
        for (long id : ids) sessions.close(id);
        check(sessions.size() == 0, "leaked sessions");
        for (Fake fake : made) check(fake.closes.get() == 1, "closed " + fake.closes.get() + " times");
        try {
            sessions.use(1, Fake::read);
            throw new AssertionError("used a closed session");
        } catch (IllegalStateException expected) { /* closed */ }
        System.out.println("CursorSessionsTest passed");
    }
}
