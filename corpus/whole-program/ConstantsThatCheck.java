import java.util.Objects;

/** An enum whose constructor makes sure that it is given everything, and works out the rest. */
public class ConstantsThatCheck {
    enum Disk {
        SMALL(512, new int[] {0, '/'}, new String[] {}, '/'),
        LARGE(4096, new int[] {0, '*', '?'}, new String[] {"AUX", "CON"}, '\\');

        private final int block;
        private final int[] illegal;
        private final String[] reserved;
        private final char separator;
        private final char other;

        Disk(int block, int[] illegal, String[] reserved, char separator) {
            this.block = block;
            this.illegal = Objects.requireNonNull(illegal, "illegal");
            this.reserved = Objects.requireNonNull(reserved, "reserved");
            this.separator = separator;
            this.other = turned(separator);
        }

        private static char turned(char separator) {
            if (separator == '/') {
                return '\\';
            }
            if (separator == '\\') {
                return '/';
            }
            throw new IllegalArgumentException(String.valueOf(separator));
        }

        boolean takes(int letter) {
            for (int i : illegal) {
                if (i == letter) {
                    return false;
                }
            }
            return true;
        }
    }

    public static void main(String[] args) {
        for (Disk disk : Disk.values()) {
            System.out.println(disk + " " + disk.block + " " + disk.takes('?') + " " + disk.separator + disk.other);
        }
        Class<?>[] numbers = {Integer.TYPE, Double.TYPE, Integer.class};
        for (Class<?> number : numbers) {
            System.out.println(number.getName() + " " + (number == int.class));
        }
        char[] letters = "word".toCharArray();
        System.out.println(Character.codePointAt(letters, 1) + " " + Character.codePointBefore("word", 4) + " " + "word".codePointBefore(1));
    }
}
