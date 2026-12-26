/** Fields that are said to be null or 0 at first, and get their value in the constructor. */
public class FieldsThatSayNothing {
    static class Bead {
        Bead next = null;
        int value;

        Bead(int value) {
            this.value = value;
        }
    }

    static class Ring {
        private int size = 0;
        private Bead head = null;
        private String name = null;
        private int[] sums = null;
        private boolean open = false;
        private Bead last = null;

        Ring(int first) {
            head = new Bead(first);
            head.next = head;
            name = "ring " + first;
            sums = new int[first];
            size = 1;
        }

        void add(int value) {
            Bead bead = new Bead(value);
            bead.next = head.next;
            head.next = bead;
            sums[size % sums.length] += value;
            size++;
            open = !open;
            if (value > 5) {
                last = bead;
            }
        }

        int total() {
            int total = head.value;
            for (Bead at = head.next; at != head; at = at.next) {
                total += at.value;
            }
            return total;
        }
    }

    static class Base {
        Base() {
            start();
        }

        void start() {
        }
    }

    static class Late extends Base {
        String text = null;
        int times;

        @Override
        void start() {
            text = "early";
            times++;
        }
    }

    public static void main(String[] args) {
        Ring ring = new Ring(3);
        ring.add(4);
        System.out.println(ring.last == null);
        ring.add(6);
        System.out.println(ring.name + ": " + ring.total() + " " + ring.size + " " + ring.sums[1] + " " + ring.sums[2]);
        System.out.println(ring.open + " " + ring.last.value);
        Late late = new Late();
        System.out.println(late.text + " " + late.times);
    }
}
