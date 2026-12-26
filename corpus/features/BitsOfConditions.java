/** Conditions as numbers, and characters as the numbers that they stand for. */
public class BitsOfConditions {
    static int parity(long word) {
        int count = 0;
        while (word != 0) {
            count += (word & 1) == 1 ? 1 : 0;
            word >>>= 1;
        }
        return count % 2 == 0 ? 0 : 1;
    }

    static int binary(String text) {
        int number = 0;
        for (int i = 0; i < text.length(); i++) {
            number = number * 2 + (text.charAt(i) - 48);
        }
        return number;
    }

    static int digits(String text) {
        int sum = 0;
        for (char c : text.toCharArray()) {
            sum += c - '0';
        }
        return sum + text.charAt(0);
    }

    static int[] counts(String text) {
        int[] counts = new int[26];
        for (int i = 0; i < text.length(); i++) {
            counts[text.charAt(i) - 'a']++;
        }
        return counts;
    }

    static long shift(String text, int by) {
        int first = text.length() > by ? 1 : 0;
        long far = text.isEmpty() ? 0 : 1;
        double part = by > 2 ? 1 : 0;
        return first + far + (long) (part * 4);
    }

    public static void main(String[] args) {
        System.out.println(parity(7) + " " + parity(6) + " " + binary("1011") + " " + digits("4711"));
        int[] c = counts("banana");
        System.out.println(c[0] + " " + c[1] + " " + c[13] + " " + shift("abc", 2) + shift("abc", 3) + shift("", 0));
    }
}
