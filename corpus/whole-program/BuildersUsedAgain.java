import java.util.ArrayDeque;

/** Text builders that are taken from a pool and given back to it, and a value that is a text or a builder. */
public class BuildersUsedAgain {
    static final class Pool {
        private final ArrayDeque<StringBuilder> free = new ArrayDeque<>();
        private int made;

        StringBuilder borrow() {
            StringBuilder free = this.free.poll();
            if (free == null) {
                made++;
                return new StringBuilder(64);
            }
            return free;
        }

        String release(StringBuilder builder) {
            String text = builder.toString();
            drop(builder);
            return text;
        }

        void drop(StringBuilder builder) {
            if (free.size() < 4) {
                builder.setLength(0);
                free.push(builder);
            }
        }
    }

    static final class Value {
        private final Pool pool;
        private String text;
        private StringBuilder builder;

        Value(Pool pool) {
            this.pool = pool;
        }

        void add(String more) {
            if (builder != null) {
                builder.append(more);
            } else if (text != null) {
                flip();
                builder.append(more);
            } else {
                text = more;
            }
        }

        private void flip() {
            builder = pool.borrow();
            builder.append(text);
            text = null;
        }

        void reset() {
            if (builder != null) {
                pool.drop(builder);
                builder = null;
            }
            text = null;
        }

        String value() {
            if (builder != null) {
                text = pool.release(builder);
                builder = null;
                return text;
            }
            return text != null ? text : "";
        }
    }

    static final class Joiner {
        private final Pool pool;
        private final String between;
        private StringBuilder joined;
        private boolean first = true;

        Joiner(Pool pool, String between) {
            this.pool = pool;
            this.between = between;
            this.joined = pool.borrow();
        }

        Joiner add(Object part) {
            if (!first) {
                joined.append(between);
            }
            joined.append(part);
            first = false;
            return this;
        }

        String complete() {
            String text = pool.release(joined);
            joined = null;
            return text;
        }
    }

    public static void main(String[] args) {
        Pool pool = new Pool();
        Value value = new Value(pool);
        System.out.println("[" + value.value() + "]");
        value.add("one");
        System.out.println(value.value());
        value.add(", two");
        value.add(", three");
        System.out.println(value.value() + " " + value.value().length());
        value.reset();
        value.add("again");
        value.add("!");
        value.reset();
        System.out.println("[" + value.value() + "] " + pool.made + " " + pool.free.size());
        for (int i = 1; i < 4; i++) {
            Joiner joiner = new Joiner(pool, "/");
            for (int k = 0; k < i; k++) {
                joiner.add(k * k).add(k % 2 == 0);
            }
            System.out.println(joiner.complete());
        }
        System.out.println(pool.made + " " + pool.free.size());
    }
}
