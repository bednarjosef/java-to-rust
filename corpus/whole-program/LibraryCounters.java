// Library classes that hold one thing for several objects: counters, references, joiners of texts,
// and variables of the one thread there is.
import java.util.*;
import java.util.concurrent.atomic.*;

public class LibraryCounters {
    static final ThreadLocal<Integer> DEPTH = ThreadLocal.withInitial(() -> 3);
    static final ThreadLocal<String> NAME = new ThreadLocal<>();

    interface Task {
        void run(int n);
    }

    static void times(int n, Task t) {
        for (int i = 0; i < n; i++) {
            t.run(i);
        }
    }

    public static void main(String[] args) {
        StringJoiner names = new StringJoiner(", ", "[", "]");
        names.setEmptyValue("none");
        System.out.println(names);
        for (String s : List.of("a", "b", "c")) {
            names.add(s);
        }
        System.out.println(names + " " + names.length());
        AtomicInteger count = new AtomicInteger();
        times(5, i -> count.addAndGet(i));
        times(2, i -> System.out.println("at " + count.incrementAndGet()));
        System.out.println(count.get());
        AtomicLong total = new AtomicLong(1L);
        total.updateAndGet(x -> x * 40L);
        System.out.println(total);
        AtomicReference<String> last = new AtomicReference<>("start");
        times(3, i -> last.set("at " + i));
        System.out.println(last.get());
        System.out.println(DEPTH.get());
        DEPTH.set(DEPTH.get() + 1);
        System.out.println(DEPTH.get() + " " + NAME.get());
        java.util.concurrent.atomic.AtomicBoolean done = new java.util.concurrent.atomic.AtomicBoolean();
        if (done.compareAndSet(false, true)) {
            System.out.println("once");
        }
        System.out.println(done.get());
    }
}
