/** The numbers of the halves that characters outside of the first 65,536 are written with in Java. */
public class HalvesOfCharacters {
    static boolean whole(int code) {
        return code < Character.MIN_SURROGATE || code > Character.MAX_SURROGATE;
    }

    static int units(int code) {
        return code < Character.MIN_SUPPLEMENTARY_CODE_POINT ? 1 : 2;
    }

    public static void main(String[] args) {
        int[] codes = {65, 0xd7ff, 0xd800, 0xdbff, 0xdfff, 0xe000, 0x1f600};
        long sum = 0;
        for (int code : codes) {
            System.out.println(code + " " + whole(code) + " " + units(code));
            if (!whole(code)) {
                sum += code - (long) Character.MIN_HIGH_SURROGATE;
            }
        }
        System.out.println(sum + " " + (int) '\udc00');
    }
}
