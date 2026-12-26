// A number that is not there cannot be counted on: `w++` and `w += 2` fail there, and whoever waits
// for the failure gets it.
public class CountedOnFromNothing {
    static class Tally {
        Integer seen;
        Integer[] by = new Integer[2];

        void more() {
            seen++;
        }
    }

    static Integer find(int n) {
        return n > 2 ? n : null;
    }

    static String next(int n) {
        try {
            Integer found = find(n);
            found++;
            return "next is " + found;
        } catch (NullPointerException e) {
            return "nothing after " + n;
        }
    }

    static int twice(int n) {
        Integer found = find(n);
        int before = -1;
        try {
            before = found++ + 1;
            found += found;
        } catch (NullPointerException e) {
            return before;
        }
        return found + before;
    }

    public static void main(String[] args) {
        System.out.println(next(1) + ", " + next(3));
        System.out.println(twice(2) + " " + twice(5));
        Tally tally = new Tally();
        for (int i = 0; i < 3; i++) {
            try {
                tally.more();
                tally.by[i % 2] += i;
            } catch (NullPointerException e) {
                System.out.println("begin at " + i);
                tally.seen = i;
                tally.by[1 - i % 2] = 10;
            }
        }
        System.out.println(tally.seen + " " + tally.by[0] + " " + tally.by[1]);
    }
}
