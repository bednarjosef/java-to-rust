/** Loops that count down to something other than a number that is written there. */
public class CountingDownToWhatIsThere {
    private int least = 3;

    static long ways(int[] weights, int target) {
        long[] ways = new long[target + 1];
        ways[0] = 1;
        for (int i = 0; i < weights.length; i++) {
            for (int s = target; s >= weights[i]; s--) {
                ways[s] += ways[s - weights[i]];
            }
        }
        return ways[target];
    }

    /** The array that says where to stop is the one that changes. */
    static int climbs(int[] a, int from) {
        int steps = 0;
        for (int i = from; i >= a[0]; i--) {
            a[0]++;
            steps++;
        }
        return steps;
    }

    private void more() {
        least++;
    }

    int stops(int from) {
        int seen = 0;
        for (int i = from; i > least; i--) {
            more();
            seen += i;
        }
        return seen;
    }

    int keeps(int[] of) {
        int sum = 0;
        for (int i = of.length - 1; i >= least; i--) {
            sum += of[i];
        }
        return sum;
    }

    static int odd(int[] of, int[] bounds) {
        int sum = 0;
        for (int i = of.length - 1; i > bounds[1]; i -= 2) {
            sum = sum * 10 + of[i];
        }
        return sum;
    }

    static int below(int[] bounds, int from) {
        int count = 0;
        for (int i = from; i >= bounds[0]; i--) {
            count += i;
        }
        return count;
    }

    public static void main(String[] args) {
        System.out.println(ways(new int[] {1, 2, 3, 5}, 6) + " " + ways(new int[] {9}, 4) + " " + ways(new int[0], 0));
        System.out.println(ways(new int[] {0, 0, 1}, 1) + " " + ways(new int[] {2, 2, 2}, 4));
        System.out.println(climbs(new int[] {0}, 9) + " " + climbs(new int[] {5}, 4) + " " + climbs(new int[] {7}, 7));
        CountingDownToWhatIsThere it = new CountingDownToWhatIsThere();
        System.out.println(it.keeps(new int[] {1, 2, 3, 4, 5, 6}) + " " + it.keeps(new int[0]) + " " + it.keeps(new int[3]));
        System.out.println(it.stops(10) + " " + it.least + " " + it.stops(2) + " " + it.least);
        int[] of = {1, 2, 3, 4, 5, 6, 7};
        System.out.println(odd(of, new int[] {0, 0}) + " " + odd(of, new int[] {0, 6}) + " " + odd(new int[0], new int[] {0, 1}));
        System.out.println(below(new int[] {-2}, 3) + " " + below(new int[] {0}, 0) + " " + below(new int[] {1}, 0));
    }
}
