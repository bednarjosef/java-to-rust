import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Fields that are given a value and never read. */
public class FieldsThatNothingReads {
    static class Clock {
        private final long[] ticks;

        Clock(int size) {
            ticks = new long[size];
        }
    }

    static class Cache<T> {
        private final int capacity;
        private final Map<String, T> values = new HashMap<>();
        private final T[] recent;
        private final Clock clock;
        private List<T> removed = new ArrayList<>();

        @SuppressWarnings("unchecked")
        Cache(int capacity) {
            if (capacity <= 0) {
                throw new IllegalArgumentException("no room for " + capacity);
            }
            this.capacity = capacity;
            this.recent = (T[]) new Object[capacity];
            this.clock = new Clock(capacity * 2);
        }

        int capacity() {
            return capacity;
        }
    }

    public static void main(String[] args) {
        System.out.println(new Cache<String>(3).capacity());
        try {
            System.out.println(new Cache<Integer>(0).capacity());
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
        try {
            new Clock(args.length - 1);
            System.out.println("a clock");
        } catch (NegativeArraySizeException e) {
            System.out.println("no clock");
        }
    }
}
