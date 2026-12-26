/** Numbers in types that hold more of them, or fewer. */
public class WidenedAndNarrowed {
    static final double THIRD = 1.0f / 3;
    static final float SHARE = 0.1f;

    static double twice(double x) {
        return x * 2;
    }

    public static void main(String[] args) {
        double tenth = 0.1f;
        float small = 0.1f;
        double again = small;
        double sum = 1 + 0.1f;
        System.out.println(tenth + " " + again + " " + sum + " " + THIRD);
        System.out.println(twice(0.1f) + " " + twice(SHARE) + " " + twice(0.1));
        double[] all = {0.1f, 0.5f};
        System.out.println(all[0] + all[1]);

        double big = args.length + 1e10;
        System.out.println((byte) big + " " + (short) big + " " + (int) (char) big + " " + (int) big);
        float wide = args.length + 3e9f;
        System.out.println((byte) wide + " " + (short) wide + " " + (long) wide);

        Long count = args.length + 300L;
        Double ratio = args.length - 300.7;
        System.out.println(count.byteValue() + " " + ratio.byteValue() + " " + ratio.shortValue());
        System.out.println(Integer.valueOf(300).byteValue() + " " + Double.valueOf(1e20).shortValue());
    }
}
