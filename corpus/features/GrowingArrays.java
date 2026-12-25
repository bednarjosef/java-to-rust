// Arrays that grow by hand, with a count of the elements in use: as fields, as locals and as statics,
// with elements that are put in, taken out, moved up and down, and forgotten.
import java.util.Arrays;

public class GrowingArrays {
    static class IntList {
        private int[] data = new int[4];
        private int size;

        void add(int value) {
            if (size == data.length) {
                int[] bigger = new int[data.length * 2];
                for (int i = 0; i < size; i++) {
                    bigger[i] = data[i];
                }
                data = bigger;
            }
            data[size] = value;
            size++;
        }

        void insert(int at, int value) {
            ensureCapacity(size + 1);
            System.arraycopy(data, at, data, at + 1, size - at);
            data[at] = value;
            size++;
        }

        int remove(int at) {
            int old = data[at];
            System.arraycopy(data, at + 1, data, at, size - at - 1);
            size--;
            return old;
        }

        private void ensureCapacity(int wanted) {
            if (wanted > data.length) {
                data = Arrays.copyOf(data, Math.max(wanted, data.length * 2));
            }
        }

        int sum() {
            int sum = 0;
            for (int i = 0; i < size; i++) {
                sum += data[i];
            }
            return sum;
        }

        int[] toArray() {
            return Arrays.copyOf(data, size);
        }

        void sort() {
            Arrays.sort(data, 0, size);
        }

        void clear() {
            size = 0;
        }

        boolean isEmpty() {
            return size == 0;
        }

        int size() {
            return size;
        }
    }

    static class NameStack {
        private String[] names;
        private int depth;

        NameStack(int room) {
            names = new String[room];
            depth = 0;
        }

        void push(String name) {
            if (depth >= names.length) {
                grow();
            }
            names[depth++] = name;
        }

        private void grow() {
            String[] more = new String[names.length * 2 + 1];
            System.arraycopy(names, 0, more, 0, depth);
            names = more;
        }

        String pop() {
            if (depth == 0) {
                throw new IllegalStateException("nothing on the stack");
            }
            depth--;
            String name = names[depth];
            names[depth] = null;
            return name;
        }

        String peek() {
            return names[depth - 1];
        }

        String path() {
            StringBuilder out = new StringBuilder();
            for (int i = 0; i < depth; i++) {
                out.append('/').append(names[i]);
            }
            return out.toString();
        }
    }

    static class Heap {
        private long[] keys = new long[2];
        private int count = 0;

        void offer(long key) {
            if (count == keys.length) {
                keys = Arrays.copyOf(keys, count * 2);
            }
            int at = count++;
            keys[at] = key;
            while (at > 0) {
                int parent = (at - 1) / 2;
                if (keys[parent] <= keys[at]) {
                    break;
                }
                long moved = keys[parent];
                keys[parent] = keys[at];
                keys[at] = moved;
                at = parent;
            }
        }

        long poll() {
            long top = keys[0];
            count--;
            keys[0] = keys[count];
            int at = 0;
            while (true) {
                int child = 2 * at + 1;
                if (child >= count) {
                    break;
                }
                if (child + 1 < count && keys[child + 1] < keys[child]) {
                    child++;
                }
                if (keys[at] <= keys[child]) {
                    break;
                }
                long moved = keys[child];
                keys[child] = keys[at];
                keys[at] = moved;
                at = child;
            }
            return top;
        }

        boolean any() {
            return count > 0;
        }
    }

    /** The room that is left matters here, so this stays an array and a count. */
    static class Ring {
        private final int[] slots = new int[3];
        private int filled;

        boolean offer(int value) {
            if (filled == slots.length) {
                return false;
            }
            slots[filled++] = value;
            return true;
        }

        int room() {
            return slots.length - filled;
        }
    }

    static String[] log = new String[2];
    static int logged = 0;

    static void note(String line) {
        if (logged == log.length) {
            log = Arrays.copyOf(log, log.length * 2);
        }
        log[logged++] = line;
    }

    static int evaluate(String[] tokens) {
        int[] stack = new int[tokens.length];
        int top = 0;
        for (String token : tokens) {
            switch (token) {
                case "+" -> {
                    int right = stack[--top];
                    int left = stack[--top];
                    stack[top++] = left + right;
                }
                case "*" -> {
                    int right = stack[--top];
                    stack[top - 1] = stack[top - 1] * right;
                }
                default -> stack[top++] = Integer.parseInt(token);
            }
        }
        return stack[0];
    }

    static int[] evens(int[] from) {
        int[] found = new int[from.length];
        int n = 0;
        for (int value : from) {
            if (value % 2 == 0) {
                found[n++] = value;
            }
        }
        return Arrays.copyOf(found, n);
    }

    public static void main(String[] args) {
        IntList list = new IntList();
        for (int i = 0; i < 11; i++) {
            list.add(i * 7 % 10);
        }
        list.insert(3, 100);
        list.insert(0, 200);
        note("removed " + list.remove(4) + " and " + list.remove(0));
        System.out.println(list.size() + " with sum " + list.sum() + " " + Arrays.toString(list.toArray()));
        list.sort();
        System.out.println(Arrays.toString(list.toArray()));
        list.clear();
        System.out.println(list.isEmpty() + " " + list.sum());
        list.add(5);
        System.out.println(list.isEmpty() + " " + list.sum());

        NameStack stack = new NameStack(1);
        for (String name : "usr local share java".split(" ")) {
            stack.push(name);
        }
        System.out.println(stack.path() + " ends with " + stack.peek());
        note("popped " + stack.pop() + " and " + stack.pop());
        stack.push("lib");
        System.out.println(stack.path());

        Heap heap = new Heap();
        for (long key : new long[] {50, 20, 90, 10, 70, 30, 60}) {
            heap.offer(key);
        }
        StringBuilder order = new StringBuilder();
        while (heap.any()) {
            order.append(heap.poll()).append(' ');
        }
        System.out.println(order.toString().trim());

        Ring ring = new Ring();
        for (int i = 0; i < 5; i++) {
            note("ring " + ring.offer(i) + " " + ring.room());
        }

        System.out.println(evaluate("2 3 + 4 * 10 +".split(" ")));
        System.out.println(Arrays.toString(evens(new int[] {1, 2, 3, 4, 6, 9})));
        for (int i = 0; i < logged; i++) {
            System.out.println(log[i]);
        }
        try {
            stack.pop();
            stack.pop();
            stack.pop();
            stack.pop();
        } catch (IllegalStateException e) {
            System.out.println("caught: " + e.getMessage());
        }
    }
}
