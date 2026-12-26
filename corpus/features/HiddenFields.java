// Fields with the names of fields of the superclass: this.n, super.n and ((Base) this).n in one
// expression, in stores, in tests for null, and arrays of both.
public class HiddenFields {
    static class Base {
        int n = 1;
        String name = "base";
        final int[] all = {1, 2};
        Base next;

        int own() {
            return n + all[0];
        }
    }

    static class Sub extends Base {
        int n = 10;
        String name;
        final int[] all = {10, 20, 30};
        Sub next;

        int sum() {
            n += 2;
            super.n += 5;
            ((Base) this).n++;
            return n + super.n + ((Base) this).n;
        }

        String names() {
            if (name == null) {
                name = super.name + "?";
            }
            return name + super.name;
        }

        int elements() {
            int sum = 0;
            for (int i = 0; i < super.all.length; i++) {
                sum += super.all[i] * all[i];
                all[i] = super.all[i];
            }
            return sum + all[2] + all[1];
        }

        String links() {
            if (next != null) {
                return "sub " + next.n;
            }
            if (super.next != null) {
                return "base " + super.next.n;
            }
            return "none";
        }

        void set(int n) {
            this.n = n;
            super.n = n * 2;
            super.name = "changed";
        }
    }

    public static void main(String[] args) {
        Sub s = new Sub();
        System.out.println(s.sum() + " " + s.names() + " " + s.elements() + " " + s.links() + " " + s.own());
        ((Base) s).next = new Base();
        System.out.println(s.links());
        s.next = s;
        System.out.println(s.links() + " " + ((Base) s).next.n);
        s.set(4);
        Base b = s;
        System.out.println(s.n + " " + b.n + " " + s.name + " " + b.name + " " + s.own() + " " + s.sum());
        s.name = null;
        System.out.println(s.names());
    }
}
