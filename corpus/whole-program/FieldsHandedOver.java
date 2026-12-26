import java.util.ArrayList;
import java.util.List;

/** Methods that are given a field of their own object. */
public class FieldsHandedOver {
    static class Heap {
        private int[] items = new int[2];
        private int count;
        private List<String> log = new ArrayList<>();

        void add(int item) {
            if (count == items.length) {
                grow(items);
            }
            items[count] = item;
            count++;
            up(items, count - 1);
        }

        private void grow(int[] old) {
            items = new int[old.length * 2];
            for (int i = 0; i < old.length; i++) {
                items[i] = old[i];
            }
            log.add("grown from " + old.length);
        }

        private void up(int[] of, int at) {
            if (at == 0) {
                return;
            }
            int above = (at - 1) / 2;
            if (of[above] > of[at]) {
                swap(of, above, at);
                log.add("up " + above);
                up(of, above);
            }
        }

        private void swap(int[] of, int a, int b) {
            int kept = of[a];
            of[a] = of[b];
            of[b] = kept;
        }

        int take() {
            int least = items[0];
            count--;
            items[0] = items[count];
            down(items, 0, count);
            return least;
        }

        private void down(int[] of, int at, int end) {
            int next = 2 * at + 1;
            if (next >= end) {
                return;
            }
            if (next + 1 < end && of[next + 1] < of[next]) {
                next++;
            }
            if (of[next] < of[at]) {
                swap(of, next, at);
                log.add("down " + next);
                down(of, next, end);
            }
        }

        void clear() {
            items = new int[2];
            count = 0;
            log = new ArrayList<>();
        }
    }

    public static void main(String[] args) {
        Heap heap = new Heap();
        for (int n : new int[] {5, 3, 8, 1, 9, 2}) {
            heap.add(n);
        }
        System.out.println(heap.log);
        StringBuilder out = new StringBuilder();
        while (heap.count > 0) {
            out.append(heap.take()).append(' ');
        }
        System.out.println(out.toString().trim() + " " + heap.log.size());
        heap.clear();
        heap.add(4);
        System.out.println(heap.take() + " " + heap.log);
    }
}
