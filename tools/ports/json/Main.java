import com.eclipsesource.json.*;

public class Main {
    public static void main(String[] args) {
        String text = "{\"name\": \"lamp\", \"price\": 12.5, \"tags\": [\"home\", \"light\\n\", 3, true, null], \"size\": {\"w\": 10, \"h\": -2e3}}";
        JsonObject object = Json.parse(text).asObject();
        System.out.println(object.toString());
        System.out.println(object.getString("name", "?") + " " + object.getDouble("price", 0) + " " + object.getInt("count", 7));
        for (JsonValue tag : object.get("tags").asArray()) {
            System.out.println(tag + " " + tag.isString() + " " + tag.isNumber());
        }
        for (JsonObject.Member member : object) {
            System.out.println(member.getName() + " -> " + member.getValue());
        }
        object.add("extra", Json.array(1, 2, 3)).set("price", 13);
        object.remove("size");
        System.out.println(object.toString(WriterConfig.PRETTY_PRINT));
        System.out.println(object.names() + " " + object.size() + " " + object.isEmpty());
        System.out.println(Json.parse("[1,2]").equals(Json.array(1, 2)));
        for (String bad : new String[] {"{", "[1,]", "tru", "\"a", "{\"a\" 1}", "01"}) {
            try {
                System.out.println(Json.parse(bad));
            } catch (ParseException e) {
                System.out.println(e.getMessage() + " at " + e.getLocation());
            }
        }
    }
}
