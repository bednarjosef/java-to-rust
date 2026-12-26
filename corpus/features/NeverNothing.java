/** Values that are never missing, asked for once more: what makes them still runs. */
public class NeverNothing {
    static int made;

    static String next() {
        made++;
        return "n" + made;
    }

    static int[] row(int n) {
        System.out.println("row " + n);
        return new int[n];
    }

    public static void main(String[] args) {
        if (next() == null) System.out.println("never");
        System.out.println(made);
        System.out.println(row(3) != null);
        boolean gone = next() == null && next() != null;
        System.out.println(made + " " + gone);
        String said = null != next() ? "there" : "gone";
        System.out.println(said + " " + made);
        while (next() == null) made = 100;
        System.out.println(made);
    }
}
