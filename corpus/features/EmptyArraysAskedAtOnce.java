/** New arrays without elements, where nothing else says what they would hold. */
public class EmptyArraysAskedAtOnce {
    static int sum(int[] items) {
        int sum = 0;
        for (int item : items) {
            sum += item;
        }
        return sum;
    }

    public static void main(String[] args) {
        System.out.println("[" + String.valueOf(new char[0]) + new String(new char[0]) + "]");
        System.out.println(new String[0].length + sum(new int[0]) + new int[0].clone().length);
        for (int item : new int[0]) {
            System.out.println(item);
        }
        int[] none = new int[0];
        char[] letters = {};
        System.out.println(none.length + " " + new int[0][3].length + String.valueOf(letters) + ".");
    }
}
