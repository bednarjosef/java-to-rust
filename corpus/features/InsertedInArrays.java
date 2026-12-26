// Arrays made longer or shorter by one with two copies of stretches, where a position that is out of
// range fails and the caller catches that.
public class InsertedInArrays {
    static int[] insert(int[] values, int value, int at) {
        if (at < 0 || at > values.length) {
            throw new IllegalArgumentException("no place " + at + " in " + values.length);
        }
        int[] more = new int[values.length + 1];
        System.arraycopy(values, 0, more, 0, at);
        more[at] = value;
        System.arraycopy(values, at, more, at + 1, values.length - at);
        return more;
    }

    static int[] without(int[] values, int at) {
        if (at < 0 || at >= values.length) {
            throw new IllegalArgumentException("nothing at " + at);
        }
        int[] fewer = new int[values.length - 1];
        System.arraycopy(values, 0, fewer, 0, at);
        System.arraycopy(values, at + 1, fewer, at, values.length - at - 1);
        return fewer;
    }

    static String shown(int[] values) {
        StringBuilder sb = new StringBuilder("[");
        for (int i = 0; i < values.length; i++) {
            if (i > 0) {
                sb.append(' ');
            }
            sb.append(values[i]);
        }
        return sb.append(']').toString();
    }

    public static void main(String[] args) {
        int[] values = {10, 20, 30};
        for (int at = -1; at < 6; at += 2) {
            try {
                values = insert(values, at, at + 1);
                System.out.println(shown(values));
            } catch (IllegalArgumentException e) {
                System.out.println("not inserted: " + e.getMessage());
            }
        }
        for (int at = 4; at >= -1; at -= 3) {
            try {
                values = without(values, at);
                System.out.println(shown(values));
            } catch (IllegalArgumentException e) {
                System.out.println("not taken: " + e.getMessage());
            }
        }
    }
}
