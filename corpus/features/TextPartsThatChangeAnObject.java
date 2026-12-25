// One text whose later parts change the object that its earlier parts read: each part shows what
// was there when its turn came.
public class TextPartsThatChangeAnObject {
    static class Counter {
        int count;
        String last = "none";
        final int[] seen = new int[4];

        int next(String who) {
            seen[count % seen.length] = who.length();
            last = who;
            return ++count;
        }
    }

    static int twice(Counter c, String who) {
        c.next(who);
        return c.next(who + who);
    }

    int total = 5;
    String label = "start";

    String change(int by) {
        total += by;
        label = label + by;
        return "changed by " + by;
    }

    void report() {
        System.out.println(total + " " + change(3) + " " + total + " " + label + " " + change(4) + " " + label);
        String text = label + "/" + change(1) + "/" + label;
        System.out.println(text);
    }

    public static void main(String[] args) {
        Counter c = new Counter();
        System.out.println(c.count + " " + c.next("ab") + " " + c.count);
        System.out.println(c.last + " " + twice(c, "xyz") + " " + c.last + " " + c.count);
        System.out.println(c.seen[0] + " " + c.next("four") + c.next("fives") + " " + c.seen[0]);
        System.out.println("size " + c.count + ", then " + twice(c, "q") + ", then " + c.count);
        new TextPartsThatChangeAnObject().report();
    }
}
