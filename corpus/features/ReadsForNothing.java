// Values that nothing reads, where working them out can end the program.
public class ReadsForNothing {
    static final int[] SIZES = {4, 5, 6};

    static int place(int[] of, int at) {
        int size = of[at];
        return at;
    }

    static String tried(int at) {
        try {
            return "place " + place(SIZES, at);
        } catch (ArrayIndexOutOfBoundsException e) {
            return "no place " + at;
        }
    }

    public static void main(String[] args) {
        System.out.println(tried(1));
        System.out.println(tried(args.length + 7));
        int[] few = new int[2];
        System.arraycopy(SIZES, 1, few, 0, 2);
        System.out.println(SIZES.length);
        int last = SIZES.length + args.length;
        System.out.println("before");
        int past = SIZES[last];
        System.out.println("not reached");
    }
}
