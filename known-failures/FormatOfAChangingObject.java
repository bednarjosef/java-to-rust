public class FormatOfAChangingObject {
    static class Till {
        int sales;

        int sell() {
            sales++;
            return sales;
        }

        @Override
        public String toString() {
            return "till " + sales;
        }
    }

    public static void main(String[] args) {
        Till till = new Till();
        System.out.println(String.format("%s|%d|%s", till, till.sell(), till));
    }
}
