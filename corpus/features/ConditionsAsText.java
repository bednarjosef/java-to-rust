public class ConditionsAsText {
    static String told(boolean c) {
        return c ? "true" : "false";
    }

    static void report(boolean ok, String what) {
        System.out.println(what + (ok ? " holds" : " fails"));
    }

    public static void main(String[] args) {
        int n = args.length;
        report(n == 0, told(n > 3) + "?");
        report(n < 2, n == 0 ? "true" : "false");
        String all = "";
        for (int i = 0; i < 3; i++) {
            String one = i % 2 == n ? "true" : "false";
            all = all.isEmpty() ? one : all + "," + one;
        }
        report(all.length() > 9, all);
    }
}
