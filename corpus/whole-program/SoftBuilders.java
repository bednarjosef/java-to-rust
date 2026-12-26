import java.lang.ref.SoftReference;
import java.util.ArrayDeque;
import java.util.List;
import java.util.function.Supplier;

/** Builders from a pool that the runtime may empty at any time, and texts that only need one sometimes. */
public class SoftBuilders {
    static class Pool<T> {
        final ThreadLocal<SoftReference<ArrayDeque<T>>> free;
        private final Supplier<T> maker;
        static final int MOST = 3;

        Pool(Supplier<T> maker) {
            this.maker = maker;
            this.free = ThreadLocal.withInitial(() -> new SoftReference<>(new ArrayDeque<>()));
        }

        T borrow() {
            ArrayDeque<T> stack = stack();
            if (!stack.isEmpty()) {
                return stack.pop();
            }
            return maker.get();
        }

        void release(T value) {
            ArrayDeque<T> stack = stack();
            if (stack.size() < MOST) {
                stack.push(value);
            }
        }

        ArrayDeque<T> stack() {
            ArrayDeque<T> stack = free.get().get();
            if (stack == null) {
                stack = new ArrayDeque<>();
                free.set(new SoftReference<>(stack));
            }
            return stack;
        }
    }

    static final Pool<StringBuilder> BUILDERS = new Pool<>(() -> new StringBuilder(64));
    static final Pool<char[]> LETTERS = new Pool<>(() -> new char[16]);

    static void check(Object o) {
        if (o == null) {
            throw new IllegalArgumentException("Object must not be null");
        }
    }

    static String text(StringBuilder builder) {
        check(builder);
        String text = builder.toString();
        drop(builder);
        return text;
    }

    static void drop(StringBuilder builder) {
        if (builder.length() <= 1024) {
            builder.delete(0, builder.length());
            BUILDERS.release(builder);
        }
    }

    static class Joiner {
        StringBuilder joined = BUILDERS.borrow();
        final String between;
        boolean first = true;

        Joiner(String between) {
            this.between = between;
        }

        Joiner add(Object part) {
            check(joined);
            if (!first)
                joined.append(between);
            joined.append(part);
            first = false;
            return this;
        }

        String complete() {
            String text = text(joined);
            joined = null;
            return text;
        }
    }

    static class Value {
        private String value;
        private StringBuilder builder;

        void set(String text) {
            reset();
            value = text;
        }

        void add(String more) {
            if (builder != null) {
                builder.append(more);
            } else if (value != null) {
                flip();
                builder.append(more);
            } else {
                value = more;
            }
        }

        private void flip() {
            builder = BUILDERS.borrow();
            builder.append(value);
            value = null;
        }

        void reset() {
            if (builder != null) {
                drop(builder);
                builder = null;
            }
            value = null;
        }

        String value() {
            if (builder != null) {
                value = text(builder);
                builder = null;
                return value;
            }
            return value != null ? value : "";
        }
    }

    static String backwards(String text) {
        char[] letters = LETTERS.borrow();
        int n = Math.min(text.length(), letters.length);
        for (int i = 0; i < n; i++) {
            letters[i] = text.charAt(text.length() - 1 - i);
        }
        String done = new String(letters, 0, n);
        LETTERS.release(letters);
        return done;
    }

    public static void main(String[] args) {
        Value value = new Value();
        for (String part : List.of("one", ", two", ", three")) {
            value.add(part);
            System.out.println(value.value());
        }
        value.reset();
        value.add("again");
        value.add("!");
        System.out.println(value.value());
        value.set("set");
        System.out.println(value.value() + " " + backwards("letters"));
        Joiner joiner = new Joiner("/");
        for (int i = 0; i < 4; i++) {
            joiner.add(i).add(i % 2 == 0);
        }
        System.out.println(joiner.complete());
        try {
            joiner.add("more");
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
