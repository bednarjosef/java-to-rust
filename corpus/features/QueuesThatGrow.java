// Loops that go on while something is less than an end that their own round moves: a queue in an array
// with a count, a count that a method changes, a builder that gets longer, and an array that is grown.
public class QueuesThatGrow {
    static int limit = 3;

    static int reached(int size) {
        int[] queue = new int[size * size];
        boolean[] seen = new boolean[size * size];
        int head = 0;
        int tail = 0;
        queue[tail++] = 0;
        seen[0] = true;
        while (head < tail) {
            int at = queue[head++];
            int row = at / size;
            int column = at % size;
            if (row + 1 < size && !seen[at + size]) {
                seen[at + size] = true;
                queue[tail++] = at + size;
            }
            if (column + 1 < size && !seen[at + 1]) {
                seen[at + 1] = true;
                queue[tail++] = at + 1;
            }
        }
        return tail;
    }

    static int doubled(int first) {
        int[] values = new int[2];
        int count = 0;
        values[count++] = first;
        for (int i = 0; i < count; i++) {
            if (values[i] < 100) {
                if (count == values.length) {
                    int[] more = new int[count * 2];
                    System.arraycopy(values, 0, more, 0, count);
                    values = more;
                }
                values[count++] = values[i] * 2 + 1;
            }
        }
        int sum = 0;
        for (int i = 0; i < count; i++) {
            sum += values[i];
        }
        return sum;
    }

    static int raise(int i) {
        if (i % 2 == 0 && limit < 9) {
            limit += 2;
        }
        return limit;
    }

    static int raised() {
        int i = 0;
        int sum = 0;
        while (i < limit) {
            sum += raise(i);
            i++;
        }
        return sum;
    }

    static String unfolded(String start) {
        StringBuilder text = new StringBuilder(start);
        int i = 0;
        while (i < text.length()) {
            char c = text.charAt(i);
            if (c > 'a') {
                text.append((char) (c - 1));
            }
            i++;
        }
        return text.toString();
    }

    static int counted(int[] values, int end) {
        int found = 0;
        int i = 0;
        while (i < end) {
            if (values[i] == 0) {
                end--;
            } else {
                found++;
            }
            i++;
        }
        return found;
    }

    static int plain(int[] values) {
        int sum = 0;
        int i = 0;
        while (i < values.length) {
            sum += values[i] * i;
            i++;
        }
        return sum;
    }

    public static void main(String[] args) {
        System.out.println("reached " + reached(4) + " of 16, " + reached(1) + " of 1");
        System.out.println("doubled " + doubled(1) + " " + doubled(50) + " " + doubled(200));
        System.out.println("raised " + raised() + " " + limit);
        System.out.println("unfolded " + unfolded("cab"));
        System.out.println("counted " + counted(new int[] {1, 0, 2, 0, 3, 4}, 6));
        System.out.println("plain " + plain(new int[] {5, 6, 7}));
    }
}
