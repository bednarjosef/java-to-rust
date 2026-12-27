import java.util.Arrays;

/**
 * Arrays inside an array, each of which has room to spare and a count of its own in a second array:
 * the neighbours of the stations of a railway, the words of an index by their first letter, and the
 * letters in the pigeonholes of an office, which are emptied every evening.
 */
public class RowsWithTheirOwnCount {
    /** Each station has as many places as there are stations. */
    static final class Railway {
        final int[][] next;
        final int[] degree;

        Railway(int stations) {
            next = new int[stations][stations];
            degree = new int[stations];
        }

        void connect(int a, int b) {
            next[a][degree[a]++] = b;
            next[b][degree[b]++] = a;
        }

        int[] distances(int from) {
            int[] far = new int[degree.length];
            Arrays.fill(far, -1);
            int[] queue = new int[degree.length];
            int head = 0;
            int tail = 0;
            far[from] = 0;
            queue[tail++] = from;
            while (head < tail) {
                int at = queue[head++];
                for (int i = 0; i < degree[at]; i++) {
                    int to = next[at][i];
                    if (far[to] < 0) {
                        far[to] = far[at] + 1;
                        queue[tail++] = to;
                    }
                }
            }
            return far;
        }

        int ends() {
            int found = 0;
            for (int d : degree) {
                if (d == 1) {
                    found++;
                }
            }
            return found;
        }
    }

    /** The rows grow when they are full. */
    static final class Index {
        private static final String[] NONE = {};
        private final String[][] words = new String[26][];
        private final int[] sizes = new int[26];

        Index() {
            Arrays.fill(words, NONE);
        }

        void add(String word) {
            int letter = word.charAt(0) - 'a';
            int size = sizes[letter];
            if (size == words[letter].length) {
                words[letter] = Arrays.copyOf(words[letter], Math.max(2, 2 * size));
            }
            words[letter][size] = word;
            sizes[letter] = size + 1;
        }

        String last(char letter) {
            int row = letter - 'a';
            return sizes[row] == 0 ? "nothing" : words[row][sizes[row] - 1];
        }

        String all(char letter) {
            StringBuilder out = new StringBuilder();
            String[] row = words[letter - 'a'];
            for (int i = 0, n = sizes[letter - 'a']; i < n; i++) {
                out.append(i == 0 ? "" : " ").append(row[i]);
            }
            return out.toString();
        }
    }

    /** What is in a pigeonhole goes, and the pigeonhole stays. */
    static final class Office {
        final int[][] holes = new int[4][8];
        final int[] counts = new int[4];
        int delivered;

        void put(int hole, int letter) {
            if (counts[hole] == holes[hole].length) {
                throw new IllegalStateException("hole " + hole + " is full");
            }
            holes[hole][counts[hole]] = letter;
            counts[hole]++;
        }

        int take(int hole) {
            if (counts[hole] == 0) {
                return -1;
            }
            counts[hole]--;
            delivered++;
            return holes[hole][counts[hole]];
        }

        void evening() {
            Arrays.fill(counts, 0);
        }

        int waiting() {
            int sum = 0;
            for (int hole = 0; hole < counts.length; hole++) {
                sum += counts[hole];
            }
            return sum;
        }
    }

    public static void main(String[] args) {
        Railway railway = new Railway(7);
        int[][] lines = {{0, 1}, {1, 2}, {2, 3}, {1, 4}, {4, 5}, {5, 0}};
        for (int[] line : lines) {
            railway.connect(line[0], line[1]);
        }
        System.out.println(Arrays.toString(railway.distances(0)) + " " + Arrays.toString(railway.distances(3)));
        System.out.println(railway.ends() + " ends");

        Index index = new Index();
        for (String word : "the quick brown fox jumps over the lazy dog that thinks twice before turning".split(" ")) {
            index.add(word);
        }
        System.out.println(index.all('t') + " / " + index.all('b') + " / " + index.all('z') + " / " + index.last('t')
                + " / " + index.last('z'));

        Office office = new Office();
        for (int day = 1; day <= 3; day++) {
            for (int letter = 0; letter < 5 * day; letter++) {
                office.put((letter * day + letter) % 4 == 3 ? 1 : letter % 3, 100 * day + letter);
            }
            System.out.println(office.waiting() + " " + office.take(0) + " " + office.take(1) + " " + office.take(3)
                    + " " + office.waiting());
            office.evening();
        }
        System.out.println(office.delivered + " " + office.waiting());
    }
}
