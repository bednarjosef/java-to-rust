// Methods that give back the builder or the array that they were given.
public class BuildersGivenBack {
    static StringBuilder bracket(StringBuilder text) {
        return text.insert(0, '[').append(']');
    }

    static StringBuilder measured(StringBuilder text) {
        text.append(text.length());
        return text;
    }

    static int[] doubled(int[] values) {
        for (int i = 0; i < values.length; i++) {
            values[i] *= 2;
        }
        return values;
    }

    static void fill(StringBuilder text, int n) {
        for (int i = 0; i < n; i++) {
            text.append(i);
        }
    }

    public static void main(String[] args) {
        StringBuilder filled = new StringBuilder();
        fill(filled, 5);
        System.out.println(filled.toString() + " " + bracket(filled) + " " + filled);
        StringBuilder other = new StringBuilder("a");
        measured(other).append("!");
        System.out.println(other);
        System.out.println(bracket(measured(new StringBuilder("xy"))));
        int[] a = {1, 2};
        System.out.println(doubled(a)[1] + " " + a[1]);
        int[] b = doubled(a);
        b[0] = 7;
        System.out.println(a[0] + " " + b[0]);
    }
}
