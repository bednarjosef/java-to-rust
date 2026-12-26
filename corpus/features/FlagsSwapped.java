public class FlagsSwapped {
    static class Flag {
        boolean on;

        boolean swap(boolean from, boolean to) {
            if (on != from) {
                return false;
            }
            on = to;
            return true;
        }
    }

    public static void main(String[] args) {
        Flag f = new Flag();
        System.out.println(f.swap(false, true));
        System.out.println(f.swap(false, true));
    }
}
