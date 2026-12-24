/** Prints much and ends inside a method. */
public class PrintsThenExits {
    static void check(long sum) {
        if (sum > 1_000_000) {
            System.out.print("enough: " + sum);
            System.exit(3);
        }
    }

    public static void main(String[] args) {
        long sum = 0;
        int i = 0;
        while (true) {
            sum += i * 7L % 1000;
            System.out.println(i + " " + sum);
            check(sum);
            i++;
        }
    }
}
