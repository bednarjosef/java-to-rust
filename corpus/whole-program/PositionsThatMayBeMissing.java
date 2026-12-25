import java.util.ArrayList;
import java.util.List;

/** Numbers where -1 stands for "there is none", and others where it is a number like any other. */
public class PositionsThatMayBeMissing {
    static class Cursor {
        private final List<String> names = new ArrayList<>();
        private int last = -1;
        private int next = 0;

        void add(String name) {
            names.add(name);
        }

        String next() {
            last = next;
            next++;
            return names.get(last);
        }

        boolean remove() {
            if (last < 0) {
                return false;
            }
            names.remove(last);
            next = last;
            last = -1;
            return true;
        }

        int indexOf(String name) {
            for (int i = 0; i < names.size(); i++) {
                if (names.get(i).equals(name)) {
                    return i;
                }
            }
            return -1;
        }

        String after(int position) {
            return position == -1 || position + 1 >= names.size() ? "nobody" : names.get(position + 1);
        }
    }

    static String extension(String path) {
        int dot = path.lastIndexOf('.');
        return dot < 0 ? "none" : path.substring(dot + 1);
    }

    static String file(String path) {
        return path.substring(path.lastIndexOf('/') + 1);
    }

    static String quoted(String text) {
        int from = text.indexOf('"');
        if (from == -1) {
            return "no quote";
        }
        int to = text.indexOf('"', from + 1);
        if (to == -1) {
            return "open quote";
        }
        return text.substring(from + 1, to);
    }

    static int count(String text, String part) {
        int times = 0;
        int at = text.indexOf(part);
        while (at >= 0) {
            times++;
            at = text.indexOf(part, at + part.length());
        }
        return times;
    }

    static int cheapest(int[] costs) {
        int best = -1;
        for (int i = 0; i < costs.length; i++) {
            if (costs[i] > 0 && (best < 0 || costs[i] < costs[best])) {
                best = i;
            }
        }
        return best;
    }

    static int sign(int n) {
        return n < 0 ? -1 : n > 0 ? 1 : 0;
    }

    static int balance(int[] changes) {
        int now = -1;
        for (int c : changes) {
            now += c;
        }
        return now;
    }

    static String value(String line) {
        int start = line.indexOf('=');
        int end = line.lastIndexOf(';');
        return line.substring(start + 1, end).trim();
    }

    public static void main(String[] args) {
        Cursor c = new Cursor();
        for (String name : new String[] {"ada", "bo", "cy", "dee"}) {
            c.add(name);
        }
        System.out.println(c.remove());
        System.out.println(c.next() + " " + c.next() + " " + c.remove() + " " + c.remove() + " " + c.next());
        for (String name : new String[] {"ada", "bo", "dee"}) {
            int at = c.indexOf(name);
            System.out.println(name + ": " + (at >= 0 ? "at " + at : "gone") + ", then " + c.after(at));
        }
        System.out.println(extension("notes.old.txt") + " " + extension("Makefile"));
        System.out.println(file("a/b/c.txt") + " " + file("c.txt"));
        System.out.println(quoted("say \"hello\" twice") + ", " + quoted("nothing") + ", " + quoted("a \" b"));
        System.out.println(count("one, two, three, four", ", ") + " " + count("one", ", "));
        int[] costs = {0, 7, 3, 0, 5};
        int best = cheapest(costs);
        System.out.println(best == -1 ? "nothing to buy" : "buy " + best + " for " + costs[best]);
        System.out.println(cheapest(new int[] {0, 0}) < 0);
        System.out.println(cheapest(costs) > 1);
        System.out.println(sign(-5) + " " + sign(0) + " " + sign(8) + " " + (sign(-1) < 0));
        System.out.println(balance(new int[] {3, -4, 1}));
        System.out.println(value("size = 12; "));
        System.out.println("abc".indexOf('c') >= 0 ? "has c" : "no c");
        System.out.println("abc".indexOf("d") != -1);
        System.out.println("abc".indexOf("ab") == 0);
        System.out.println("abc".indexOf("z"));
    }
}
