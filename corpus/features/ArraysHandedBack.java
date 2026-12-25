// Methods that give back the array or object they were given, or a new one: the usual way to let
// an array grow. The caller keeps the result under the old name, under a new one, or in a field.
public class ArraysHandedBack {
    static int[] grow(int[] a, int size) {
        if (size <= a.length) {
            return a;
        }
        int[] bigger = new int[a.length * 2];
        for (int i = 0; i < a.length; i++) {
            bigger[i] = a[i];
        }
        return bigger;
    }

    static int[] doubled(int[] a) {
        for (int i = 0; i < a.length; i++) {
            a[i] *= 2;
        }
        return a;
    }

    static class Log {
        private int[] entries = new int[1];
        private int used;

        void add(int entry) {
            entries = grow(entries, used + 1);
            entries[used++] = entry;
        }

        int sum() {
            int sum = 0;
            for (int i = 0; i < used; i++) {
                sum += entries[i];
            }
            return sum;
        }
    }

    public static void main(String[] args) {
        int[] log = new int[2];
        int n = 0;
        for (int i = 0; i < 10; i++) {
            log = grow(log, n + 1);
            log[n] = i * i;
            n++;
        }
        System.out.println(n + " " + log.length + " " + log[9]);
        Log kept = new Log();
        for (int i = 1; i <= 20; i++) {
            kept.add(i);
        }
        System.out.println(kept.sum() + " " + kept.used + " " + kept.entries.length);
        int[] same = doubled(log);
        same[0] = 77;
        System.out.println(log[0] + " " + log[3] + " " + same[9]);
    }
}
