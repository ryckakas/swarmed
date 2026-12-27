"use strict";

/** Puts something new on the page. */
function add(tag, fields, where = document.getElementById("place")) {
    const made = document.createElement(tag);
    Object.assign(made, fields);
    where.append(made);
    return made;
}
