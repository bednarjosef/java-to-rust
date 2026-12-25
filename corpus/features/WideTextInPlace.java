/** A text with letters of more than one byte that is changed at places in it. */
public class WideTextInPlace {
    public static void main(String[] args) {
        StringBuilder b = new StringBuilder("žluťoučký");
        b.insert(1, 'é');
        b.insert(3, "řš");
        b.setCharAt(0, 'Ž');
        b.deleteCharAt(4);
        System.out.println(b + " " + b.length() + " " + b.charAt(5) + b.indexOf("k"));
        b.delete(2, 4);
        System.out.println(b);
        b.replace(1, 3, "ööö");
        b.setLength(b.length() - 2);
        System.out.println(b.reverse());
        System.out.println(b.substring(2) + b.substring(1, 3));
        for (int i = 0; i < b.length(); i++) {
            if (b.charAt(i) == 'ö') System.out.print(i + " ");
        }
        System.out.println();
    }
}
