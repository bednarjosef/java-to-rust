import java.util.*;

public class ScannerLooksAhead {
    public static void main(String[] args) {
        Scanner in = new Scanner(System.in);
        int n = in.nextInt();
        System.out.println(n + " " + in.hasNext() + " " + in.hasNextInt());
        System.out.println("[" + in.nextLine() + "]");
        System.out.println("[" + in.nextLine() + "]");
        while (in.hasNextInt()) {
            System.out.println(in.nextInt());
        }
        System.out.println(in.next() + "|" + in.nextLine() + "|" + in.hasNextLine());
        while (in.hasNextLine()) {
            System.out.println("<" + in.nextLine() + ">");
        }
        System.out.println(in.hasNext());
    }
}
