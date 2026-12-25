/** Writes values the way JSON has them; a class of the program, whatever its tools are called. */
class Json {
    private final StringBuilder out = new StringBuilder();
    private int fields;

    Json field(String name, int value) {
        out.append(fields++ == 0 ? "{" : ", ").append('"').append(name).append("\": ").append(value);
        return this;
    }

    String end() {
        return out.append(fields == 0 ? "{}" : "}").toString();
    }
}
