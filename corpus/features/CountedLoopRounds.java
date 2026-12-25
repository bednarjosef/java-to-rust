import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

/** Loops with a counter whose bound or start moves, or that leave early. */
public class CountedLoopRounds {
    static int calls = 0;
    static int[] limits = {4, 0};

    static int next() {
        calls++;
        return calls;
    }

    static int halves(int n) {
        int rounds = 0;
        for (int i = 0; i < n - i; i++) {
            rounds++;
        }
        return rounds;
    }

    static boolean mirrored(String s) {
        for (int i = 0; i < s.length() - 1 - i; i++) {
            if (s.charAt(i) != s.charAt(s.length() - 1 - i)) {
                return false;
            }
        }
        return true;
    }

    static int popped() {
        ArrayDeque<Integer> left = new ArrayDeque<>(List.of(3, 3, 3, 0, 9));
        int rounds = 0;
        for (int i = 0; i < 1 + left.pop(); i++) {
            rounds++;
        }
        return rounds * 100 + left.size();
    }

    static int shrinking() {
        int rounds = 0;
        for (int i = 0; i < limits[0]; i++) {
            limits[0]--;
            rounds++;
        }
        return rounds;
    }

    static int growing() {
        List<Integer> work = new ArrayList<>(List.of(5));
        int rounds = 0;
        for (int i = 0; i < work.size(); i++) {
            int x = work.get(i);
            if (x > 0) {
                work.add(x - 1);
            }
            rounds += x;
        }
        return rounds * 100 + work.size();
    }

    static int removing() {
        List<Integer> work = new ArrayList<>(List.of(1, 2, 2, 3, 2));
        for (int i = 0; i < work.size(); i++) {
            if (work.get(i) == 2) {
                work.remove(i);
            }
        }
        return work.size();
    }

    static String builder() {
        StringBuilder sb = new StringBuilder("abcab");
        for (int i = 0; i < sb.length(); i++) {
            if (sb.charAt(i) == 'a' && i + 1 < sb.length()) {
                sb.setCharAt(i + 1, 'a');
            }
        }
        for (int i = 0; i < sb.length(); i++) {
            if (sb.charAt(i) == 'a' && sb.length() < 9) {
                sb.append('x');
            }
        }
        return sb.toString();
    }

    static String changedText(String given) {
        String s = given;
        String out = "";
        for (int i = 0; i < s.length(); i++) {
            out += s.charAt(i);
            if (s.charAt(i) == 'b') {
                s = s + "c";
            }
        }
        return out + "|" + s;
    }

    static int down() {
        int[] seen = {0};
        int sum = 0;
        for (int i = bump(seen, 6); i > seen[0]; i--) {
            sum += i;
        }
        return sum;
    }

    static int bump(int[] seen, int by) {
        seen[0] += 2;
        return by;
    }

    static String steps(int n) {
        StringBuilder out = new StringBuilder();
        for (int i = n; i >= 0; i -= 3) {
            out.append(i).append(' ');
        }
        for (int i = n; i > 1; i -= 2) {
            out.append(i).append(' ');
        }
        for (int i = 1; i <= n; i += 4) {
            out.append(i).append(' ');
        }
        for (int i = n - 1; i < n - 1; i++) {
            out.append("never");
        }
        for (int i = 5; i <= n - 20; i++) {
            out.append("never");
        }
        return out.toString();
    }

    static String after(String s) {
        int i = 0;
        for (; i < s.length(); i++) {
            if (s.charAt(i) == 'c') {
                break;
            }
        }
        int last = -1;
        for (int k = 0; k < s.length(); k++) {
            if (s.charAt(k) == 'x') {
                continue;
            }
            last = k;
            if (s.charAt(k) == 'd') {
                break;
            }
        }
        return i + " " + last;
    }

    static int nearTheTop() {
        int rounds = 0;
        for (int i = Integer.MAX_VALUE - 2; i <= Integer.MAX_VALUE; i++) {
            rounds++;
            if (rounds == 5) {
                return i;
            }
        }
        return 0;
    }

    static int overTheTop() {
        int rounds = 0;
        for (int i = Integer.MAX_VALUE - 5; i < Integer.MAX_VALUE - 1; i += 4) {
            rounds++;
            if (rounds == 4) {
                return i;
            }
        }
        return 0;
    }

    public static void main(String[] args) {
        System.out.println(halves(7) + " " + halves(0) + " " + halves(10));
        System.out.println(mirrored("abcba") + " " + mirrored("abca") + " " + mirrored(""));
        System.out.println(popped());
        System.out.println(shrinking());
        System.out.println(growing());
        System.out.println(removing());
        System.out.println(builder());
        System.out.println(changedText("abd"));
        System.out.println(down());
        System.out.println(steps(9) + steps(0) + steps(-4));
        System.out.println(after("abcxdx") + " " + after("xx") + " " + after(""));
        int sum = 0;
        for (int i = 0; i < next() / 2; i++) {
            sum += calls;
        }
        System.out.println(sum + " " + calls);
        System.out.println(nearTheTop() + " " + overTheTop());
    }
}
