/** Constructors that leave the work to another one, with values that they know. */
public class ConstructorsThatPassOn {
    static final int USUAL = 4;

    static class Stack {
        private final int[] all;
        private final String name;
        private int count;

        Stack() {
            this(USUAL);
        }

        Stack(int size) {
            this(size, "stack of " + size);
        }

        Stack(int size, String name) {
            if (size <= 0) {
                throw new IllegalArgumentException("no room: " + size);
            }
            this.name = name;
            all = new int[size];
            count = 0;
        }

        /** This one does more. */
        Stack(int[] first) {
            this(first.length + 1, "stack with " + first.length);
            for (int number : first) {
                push(number);
            }
        }

        void push(int number) {
            all[count] = number;
            count++;
        }

        @Override
        public String toString() {
            StringBuilder text = new StringBuilder(name).append(":");
            for (int i = 0; i < count; i++) {
                text.append(' ').append(all[i]);
            }
            return text.append(" (").append(all.length - count).append(" free)").toString();
        }
    }

    static Stack sized(int size) {
        return size > 2 ? new Stack(size) : new Stack(size, "small");
    }

    public static void main(String[] args) {
        Stack usual = new Stack();
        usual.push(7);
        System.out.println(usual);
        System.out.println(sized(3) + ", " + sized(1));
        System.out.println(new Stack(new int[] {1, 2, 3}));
        try {
            sized(-1);
        } catch (IllegalArgumentException e) {
            System.out.println(e.getMessage());
        }
    }
}
