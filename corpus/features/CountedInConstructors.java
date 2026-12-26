/** Counters that a constructor starts and steps at once. */
public class CountedInConstructors {
    static class Pile {
        private int[] items = new int[8];
        private int count = 0;
        private int changes;
        private long total = 0;
        private int least = 5;

        Pile(int first) {
            items[0] = first;
            count++;
            changes++;
            total += first;
            changes += 2;
            least -= 7;
        }

        Pile(int first, int second) {
            this(first);
            count++;
            items[count - 1] = second;
            changes--;
        }

        String text() {
            return count + " " + changes + " " + total + " " + least + " " + items[1];
        }

        void add(int n) {
            items[count++] = n;
            changes++;
            total += n;
            least++;
        }
    }

    public static void main(String[] args) {
        Pile one = new Pile(3);
        Pile two = new Pile(4, 9);
        System.out.println(one.text());
        System.out.println(two.text());
        two.add(6);
        System.out.println(two.text() + " " + two.items[2]);
    }
}
