// Static fields whose first values change the ones before them.
public class StaticsThatCountUp {
    static int next = 3;
    static boolean on = true;
    static final int[] IDS = {next++, next++, next};
    static final boolean[][] SWITCHES = {{on, !on}, {on ^= on, false}};
    static final int FIRST = next++;
    static final int SECOND = next *= 2;
    static int counted = count();
    static int calls = 0;

    static int count() {
        calls++;
        return calls + next;
    }

    public static void main(String[] args) {
        System.out.println(IDS[0] + " " + IDS[1] + " " + IDS[2]);
        System.out.println(FIRST + " " + SECOND + " " + next);
        System.out.println(SWITCHES[0][0] + " " + SWITCHES[0][1] + " " + SWITCHES[1][0] + " " + on);
        System.out.println(counted + " " + calls);
        System.out.println(count() + " " + calls);
    }
}
