public class Main {
    public static void main(String[] args) {
        System.out.println(new Json().field("width", 3).field("height", 4).end());
        System.out.println(new Json().end());
    }
}
