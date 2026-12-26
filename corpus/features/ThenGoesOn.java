/** Cases that return, before what the others go on with. */
public class ThenGoesOn {
    enum Kind { ONE, TWO, THREE }

    static int level(String s) {
        switch (s) {
            case "a":
                return 1;
            case "b":
            case "c":
                return 2;
            default:
                break;
        }
        int n = s.length() * 3;
        return n + 1;
    }

    static void say(Kind k, int n) {
        switch (k) {
            case ONE:
                System.out.println("one");
                return;
            case TWO:
                if (n > 3) {
                    System.out.println("big two");
                }
                return;
            case THREE:
        }
        System.out.println("on " + n);
        System.out.println("and on");
    }

    public static void main(String[] args) {
        System.out.println(level("a") + " " + level("c") + " " + level("xx"));
        for (Kind k : Kind.values()) {
            say(k, 2);
            say(k, 5);
        }
    }
}
