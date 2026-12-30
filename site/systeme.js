// Propose directement le fichier du visiteur ; sans JavaScript, le bouton mène à la liste.
const agent = navigator.userAgent;
const id = /Windows/.test(agent) ? "windows" : /Linux/.test(agent) && !/Android/.test(agent) ? "linux" : null;
if (id) {
  const link = document.getElementById(id);
  const main = document.getElementById("principal");
  main.href = link.href;
  main.textContent = id === "windows" ? "Télécharger pour Windows" : "Télécharger pour Linux";
  document.getElementById("autres").hidden = false;
  if (id === "windows") link.closest("li").classList.add("yours");
}
