namespace    = "alaydriem"
name         = "servers"
display_name = "Servers"
version      = "0.1.0"
author       = "Alaydriem"
config_path  = "config.hcl"

section "source" {
  title = "SOURCE"

  field "source.mode" {
    label   = "Server list"
    help    = "Replaces the servers on the Play screen"
    kind    = { enum = { options = [{ value = "list", label = "My servers" }, { value = "url", label = "From a URL" }], style = "segmented" } }
    default = "list"
    apply   = "Live"
  }
  field "source.url" {
    label       = "Server list URL"
    help        = "Every Servers tab request goes to this address and the game shows its answers as they are: the list, the banner, the pictures and the join details. Your sign-in token is never sent."
    kind        = "text"
    format      = "url"
    placeholder = "https://"
    show_when   = { field = "source.mode", equals = "url" }
    default     = ""
    apply       = "Live"
  }
}

section "servers" {
  title = "MY SERVERS"

  field "servers" {
    label = "MY SERVERS"
    help  = "Drag a server to the top to make it the banner\nThe first server fills the big picture at the top of the Servers tab"
    kind  = "list"
    add   = "Add server"
    item {
      field "name" {
        kind  = "text"
        label = "Name"
        row   = "address"
      }
      field "host" {
        kind  = "text"
        label = "Address"
        row   = "address"
      }
      field "port" {
        kind    = "int"
        label   = "Port"
        min     = 1
        max     = 65535
        default = 19132
        row     = "address"
      }
      field "tagline" {
        kind  = "text"
        label = "Tagline"
        hint  = "Shown under the name in the list"
      }
      field "description" {
        kind  = "text"
        label = "Description"
        hint  = "Shown on the banner"
        lines = 3
      }
      field "background" {
        kind  = "image"
        label = "Background"
        hint  = "1920 × 1080"
      }
      field "logo" {
        kind  = "image"
        label = "Logo"
        hint  = "480 × 270 · transparent"
      }
      field "card" {
        kind  = "image"
        label = "Card"
        hint  = "480 × 270"
      }
    }
    summary {
      title   = "name"
      detail  = "{host}:{port}"
      picture = "background"
    }
    show_when = { field = "source.mode", equals = "list" }
    default   = []
    apply     = "Live"
  }
}
